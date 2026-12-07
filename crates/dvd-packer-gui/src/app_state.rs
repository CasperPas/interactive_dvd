//! The window's state: source and parsed disc, ffmpeg, settings, the
//! per-disc choices and the job. Worker messages and user actions change
//! it here; drawing only reads it and queues [`UiAction`]s.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use dvd_core::manifest::StructureOptions;
use dvd_transcode::{PackSummary, StructureCheck, VideoCodec};

use crate::advanced_choices::{
    StashedChoices, TestState, extra_problems, extra_text_of, take_codec,
};

use crate::loaded_data::{LoadedDisc, ToolsInfo};
use crate::progress_model::PackProgress;
use crate::settings_mapping::{JobChoices, JobRecord, job_record};
use crate::settings_store::GuiSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Summary,
    Video,
    AudioSubtitles,
    Structure,
}

#[derive(Debug, Clone)]
pub enum DiscStatus {
    Empty,
    Loading,
    Loaded(Box<LoadedDisc>),
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum ToolsStatus {
    Probing,
    Ready(Box<ToolsInfo>),
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum JobStatus {
    Idle,
    Running {
        progress: PackProgress,
        cancelling: bool,
    },
    Finished(Box<PackSummary>),
    Failed(String),
    Cancelled,
}

/// Something a panel asks for that needs the worker or a dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    OpenSource(PathBuf),
    UseFfmpeg(Option<PathBuf>),
    Start,
    Cancel,
    /// Run the last job again (its work folder resumes it).
    Resume,
    DiscardInterrupted,
    StructureChanged,
    /// Encode one second with the video settings as they are (Advanced section).
    TestSettings,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub settings: GuiSettings,
    pub source: Option<PathBuf>,
    pub disc: DiscStatus,
    pub tools: ToolsStatus,
    /// Number of the latest ffmpeg check; results of older checks are ignored.
    pub tools_request: u64,
    pub output: Option<PathBuf>,
    /// The output path was derived from the disc, not chosen.
    pub output_is_default: bool,
    pub structure: StructureOptions,
    pub structure_check: Option<Result<StructureCheck, String>>,
    pub exclude_tracks: BTreeSet<String>,
    pub job: JobStatus,
    /// Options of the job started last.
    pub last_job: Option<JobRecord>,
    pub log: Vec<String>,
    pub tab: Tab,
    /// A one-line note (e.g. a remembered encoder that is gone).
    pub notice: Option<String>,
    /// One-shot request to open (`true`) or close every Structure section.
    pub structure_open: Option<bool>,
    /// One-shot request to open (`true`) or close the Advanced section.
    pub advanced_open: Option<bool>,
    /// The Extra options box text of the current encoder.
    pub advanced_extra: String,
    /// What each other encoder kept while the window is open.
    pub advanced_stash: BTreeMap<VideoCodec, StashedChoices>,
    /// The last "Test settings" request.
    pub settings_test: TestState,
}

impl AppState {
    pub fn new(settings: GuiSettings) -> Self {
        let advanced_extra = settings
            .video
            .as_ref()
            .map(extra_text_of)
            .unwrap_or_default();
        Self {
            settings,
            source: None,
            disc: DiscStatus::Empty,
            tools: ToolsStatus::Probing,
            tools_request: 1,
            output: None,
            output_is_default: true,
            structure: StructureOptions::default(),
            structure_check: None,
            exclude_tracks: BTreeSet::new(),
            job: JobStatus::Idle,
            last_job: None,
            log: Vec::new(),
            tab: Tab::Summary,
            notice: None,
            structure_open: None,
            advanced_open: None,
            advanced_extra,
            advanced_stash: BTreeMap::new(),
            settings_test: TestState::NotTested,
        }
    }

    /// A new source is being parsed; the previous disc's choices go.
    pub fn begin_open(&mut self, path: PathBuf) {
        self.settings.last_source = Some(path.clone());
        self.source = Some(path);
        self.disc = DiscStatus::Loading;
        self.structure = StructureOptions::default();
        self.structure_check = None;
        self.exclude_tracks.clear();
        self.settings.audio.track_codecs.clear();
        if self.output_is_default {
            self.output = None;
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.job, JobStatus::Running { .. })
    }

    pub fn loaded(&self) -> Option<&LoadedDisc> {
        match &self.disc {
            DiscStatus::Loaded(d) => Some(d),
            _ => None,
        }
    }

    pub fn tools(&self) -> Option<&ToolsInfo> {
        match &self.tools {
            ToolsStatus::Ready(t) => Some(t),
            _ => None,
        }
    }

    /// Makes `codec` the encoder of the settings, as the window's encoder
    /// list does. False when there are no settings or ffmpeg is not checked.
    pub fn choose_encoder(&mut self, codec: VideoCodec) -> bool {
        let ten_bit_ok: Vec<VideoCodec> = match self.tools() {
            Some(info) => info
                .codecs
                .iter()
                .copied()
                .filter(|c| info.tools.ten_bit_usable(*c))
                .collect(),
            None => return false,
        };
        let Some(video) = self.settings.video.as_mut() else {
            return false;
        };
        take_codec(
            video,
            codec,
            &ten_bit_ok,
            &mut self.advanced_extra,
            &mut self.advanced_stash,
        );
        self.settings.preset = None;
        true
    }

    /// The job the window describes now, or why it cannot start.
    pub fn job_to_start(&self) -> Result<JobRecord, String> {
        if self.is_running() {
            return Err("A pack is already running.".to_owned());
        }
        match &self.disc {
            DiscStatus::Loaded(_) => {}
            DiscStatus::Loading => return Err("The disc is still being read.".to_owned()),
            DiscStatus::Failed(e) => return Err(e.clone()),
            DiscStatus::Empty => {}
        }
        if let ToolsStatus::Failed(e) = &self.tools {
            return Err(e.clone());
        }
        if let Some(video) = &self.settings.video
            && let Some(problem) = extra_problems(video.codec, &self.advanced_extra).first()
        {
            return Err(format!("Advanced options: {problem}"));
        }
        if let Some(Err(e)) = &self.structure_check {
            return Err(format!("Structure options: {e}"));
        }
        job_record(&JobChoices {
            source: self.source.as_deref(),
            output: self.output.as_deref(),
            ffmpeg: self.settings.ffmpeg.as_deref(),
            video: self.settings.video.as_ref(),
            audio: &self.settings.audio,
            structure: &self.structure,
            exclude_tracks: &self.exclude_tracks,
            jobs: self.settings.jobs,
        })
    }

    /// The job was handed to the worker.
    pub fn job_started(&mut self, record: JobRecord) {
        self.settings.interrupted = Some(record.clone());
        self.last_job = Some(record);
        self.job = JobStatus::Running {
            progress: PackProgress::default(),
            cancelling: false,
        };
        self.log.clear();
    }
}
