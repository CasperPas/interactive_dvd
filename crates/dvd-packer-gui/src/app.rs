//! The eframe application: drains worker messages into the state, draws
//! the window, then carries out the actions the panels queued. Scripted
//! runs drive the same actions through [`Automation`].

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::advanced_choices::TestState;
use crate::app_state::{AppState, JobStatus, UiAction};
use crate::automation::Automation;
use crate::panels;
use crate::settings_mapping::{JobRecord, missing_encoder_message, resume_ffmpeg};
use crate::settings_store;
use crate::worker::Worker;

#[derive(Debug)]
pub struct PackerApp {
    pub state: AppState,
    worker: Worker,
    settings_path: Option<PathBuf>,
    automation: Option<Automation>,
    actions: Vec<UiAction>,
}

impl PackerApp {
    pub fn new(ctx: &egui::Context, automation: Option<Automation>) -> Self {
        dvd_ui_theme::apply(ctx);
        let settings_path = settings_store::settings_path();
        let settings = settings_path
            .as_deref()
            .map(settings_store::load)
            .unwrap_or_default();
        let mut worker = Worker::new(ctx.clone());
        let state = AppState::new(settings);
        worker.probe_tools(state.settings.ffmpeg.clone(), state.tools_request);
        Self {
            state,
            worker,
            settings_path,
            automation,
            actions: Vec::new(),
        }
    }

    /// Carries out one action (from a panel or the automation script).
    pub fn act(&mut self, action: UiAction) {
        match action {
            UiAction::OpenSource(path) => {
                if !self.state.is_running() {
                    self.state.begin_open(path.clone());
                    self.worker.load_disc(path);
                }
            }
            UiAction::UseFfmpeg(path) => {
                let request = self.state.ffmpeg_changed(path.clone());
                self.worker.probe_tools(path, request);
            }
            UiAction::Start => match self.state.job_to_start() {
                Ok(record) => self.start(record),
                Err(e) => self.state.job = JobStatus::Failed(e),
            },
            UiAction::Cancel => {
                if let JobStatus::Running { cancelling, .. } = &mut self.state.job {
                    *cancelling = true;
                    self.worker.cancel_pack();
                }
            }
            UiAction::Resume => {
                let record = self
                    .state
                    .last_job
                    .clone()
                    .or_else(|| self.state.settings.interrupted.clone());
                if let Some(record) = record {
                    self.resume(record);
                }
            }
            UiAction::DiscardInterrupted => {
                self.state.settings.interrupted = None;
                self.save_settings();
            }
            UiAction::StructureChanged => self.state.recheck_structure(),
            UiAction::TestSettings => {
                let tools = self.state.tools().map(|info| info.tools.clone());
                if let (Some(tools), Some(video)) = (tools, self.state.settings.video.clone()) {
                    self.state.settings_test = TestState::Testing;
                    self.worker.test_settings(tools, video);
                }
            }
        }
    }

    fn start(&mut self, record: JobRecord) {
        if self.worker.is_packing() {
            return;
        }
        self.worker.start_pack((&record).into());
        self.state.job_started(record);
        self.save_settings();
    }

    /// Restores a job's choices into the window and runs it again; the
    /// pack reuses whatever its work folder already holds.
    fn resume(&mut self, mut record: JobRecord) {
        if self.state.source.as_ref() != Some(&record.source) {
            self.state.begin_open(record.source.clone());
            self.worker.load_disc(record.source.clone());
        }
        self.state.output = Some(record.output.clone());
        self.state.output_is_default = false;
        self.state.structure = record.structure.clone();
        self.state.exclude_tracks = record.exclude_tracks.clone();
        self.state.set_video(record.video.clone());
        self.state.settings.audio = record.audio.clone();
        self.state.recheck_structure();
        record.ffmpeg = resume_ffmpeg(record.ffmpeg.take(), self.state.settings.ffmpeg.as_deref());
        // The window's check covers the ffmpeg the window has detected; another
        // ffmpeg named by the record is left to the pack's own check.
        let window_ffmpeg = record.ffmpeg.as_deref() == self.state.settings.ffmpeg.as_deref();
        if let Some(tools) = self.state.tools()
            && window_ffmpeg
            && !tools.tools.encoder_usable(record.video.codec)
        {
            self.state.job = JobStatus::Failed(missing_encoder_message(
                record.video.codec,
                record.ffmpeg.as_deref(),
            ));
            return;
        }
        self.start(record);
    }

    pub fn save_settings(&self) {
        if let Some(path) = &self.settings_path
            && let Err(e) = settings_store::save(path, &self.state.settings)
        {
            eprintln!("cannot save settings to {}: {e}", path.display());
        }
    }

    pub fn queue(&mut self, action: UiAction) {
        self.actions.push(action);
    }
}

impl eframe::App for PackerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        let mut finished = false;
        for message in self.worker.poll() {
            if let Some(a) = &mut self.automation {
                a.observe(&message);
            }
            finished |= matches!(message, crate::worker::WorkerMessage::PackFinished(_));
            self.state.apply(message, now);
        }
        if finished {
            self.save_settings();
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.actions.push(UiAction::OpenSource(path));
        }
        panels::draw(ui, &mut self.state, &mut self.actions);
        for action in std::mem::take(&mut self.actions) {
            self.act(action);
        }
        if let Some(mut a) = self.automation.take() {
            a.tick(self, &ctx);
            self.automation = Some(a);
        }
        if self.state.is_running() || self.automation.is_some() {
            // ETA and elapsed time move even between events.
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.worker.shutdown();
        // A pack may have succeeded while the window closed. Its work folder
        // is gone then, so it must not be offered for Resume next time.
        let packed = |m| matches!(m, crate::worker::WorkerMessage::PackFinished(Ok(_)));
        if self.worker.poll().into_iter().any(packed) {
            self.state.settings.interrupted = None;
        }
        self.save_settings();
    }
}
