//! The window's state: source and parsed disc, ffmpeg, settings, the
//! per-disc choices and the job. Worker messages and user actions change
//! it here; drawing only reads it and queues [`UiAction`]s.

use std::collections::BTreeSet;
use std::path::PathBuf;

use dvd_core::manifest::StructureOptions;
use dvd_transcode::{PackSummary, StructureCheck};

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
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub settings: GuiSettings,
    pub source: Option<PathBuf>,
    pub disc: DiscStatus,
    pub tools: ToolsStatus,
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
}

impl AppState {
    pub fn new(settings: GuiSettings) -> Self {
        Self {
            settings,
            source: None,
            disc: DiscStatus::Empty,
            tools: ToolsStatus::Probing,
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
