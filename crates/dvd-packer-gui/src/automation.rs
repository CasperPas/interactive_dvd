//! Runs a development script (`--script`) against the live window: each
//! step calls the same [`PackerApp::act`] a click would, or changes the
//! same state a widget would, so the scripted run exercises the real UI
//! state and worker. Status lines go to the script's log file.

use std::collections::VecDeque;
use std::time::Instant;

use eframe::egui;

use crate::advanced_choices::{TestState, extra_text_of};
use crate::app::PackerApp;
use crate::app_state::{DiscStatus, JobStatus, ToolsStatus, UiAction};
use crate::automation_log::AutomationLog;
use crate::automation_script::Step;
use crate::progress_model::FooterStage;
use crate::screenshot::{CaptureResult, request};
use dvd_transcode::VideoCodec;

/// Longest a wait step may take before the run gives up, seconds.
const WAIT_LIMIT: f64 = 3600.0;

#[derive(Debug)]
pub struct Automation {
    steps: VecDeque<Step>,
    /// When the step at the front started, and frames drawn since.
    step_started: Option<(Instant, u32)>,
    capture: Option<CaptureResult>,
    pub log: AutomationLog,
}

impl Automation {
    pub fn new(steps: Vec<Step>) -> Self {
        Self {
            steps: steps.into(),
            step_started: None,
            capture: None,
            log: AutomationLog::default(),
        }
    }

    pub fn observe(&mut self, message: &crate::worker::WorkerMessage) {
        self.log.observe(message);
    }

    /// Runs steps until one has to wait for a later frame.
    pub fn tick(&mut self, app: &mut PackerApp, ctx: &egui::Context) {
        while let Some(step) = self.steps.front().cloned() {
            let (started, frames) = *self.step_started.get_or_insert((Instant::now(), 0));
            let waited = started.elapsed().as_secs_f64();
            if waited > WAIT_LIMIT {
                self.log.line(&format!("timeout in {step:?}; quitting"));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                self.steps.clear();
                return;
            }
            if !self.run(&step, app, ctx, waited, frames) {
                self.step_started = Some((started, frames + 1));
                return;
            }
            self.steps.pop_front();
            self.step_started = None;
        }
    }

    /// Runs one step; `false` means "not done yet, call again next frame".
    fn run(
        &mut self,
        step: &Step,
        app: &mut PackerApp,
        ctx: &egui::Context,
        waited: f64,
        frames: u32,
    ) -> bool {
        let s = &mut app.state;
        match step {
            Step::Log(path) => self.log.open(path),
            Step::Open(path) => app.act(UiAction::OpenSource(path.clone())),
            Step::WaitReady => {
                let disc = match &s.disc {
                    DiscStatus::Loaded(d) => Some(Ok(d.badge.line())),
                    DiscStatus::Failed(e) => Some(Err(e.clone())),
                    _ => None,
                };
                let tools = match &s.tools {
                    ToolsStatus::Ready(t) => Some(Ok(t.tools.version.clone())),
                    ToolsStatus::Failed(e) => Some(Err(e.clone())),
                    ToolsStatus::Probing => None,
                };
                let (Some(disc), Some(tools)) = (disc, tools) else {
                    return false;
                };
                self.log
                    .line(&format!("ready: disc {disc:?}; ffmpeg {tools:?}"));
                if disc.is_err() || tools.is_err() {
                    self.steps.clear();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Step::Preset(name) => {
                if !s.select_preset(name) {
                    self.log.line(&format!("preset {name} is not available"));
                }
            }
            Step::Quality(q) => {
                if let Some(v) = &mut s.settings.video {
                    v.quality = *q;
                    s.settings.preset = None;
                }
            }
            Step::Ffmpeg(path) => app.act(UiAction::UseFfmpeg(Some(path.clone()))),
            Step::Output(path) => {
                s.output = Some(path.clone());
                s.output_is_default = false;
            }
            Step::SkipTitle(n) => {
                s.structure.skip_titles.push(*n);
                app.act(UiAction::StructureChanged);
            }
            Step::ExcludeTrack(tag) => {
                s.exclude_tracks.insert(tag.clone());
            }
            Step::TrackAudio(spec) => match dvd_transcode::track_options::parse_track_codec(spec) {
                Ok((tag, codec)) => {
                    s.settings.audio.track_codecs.insert(tag, codec);
                }
                Err(e) => self.log.line(&e),
            },
            Step::Tab(tab) => s.tab = *tab,
            Step::Expand => s.structure_open = Some(true),
            Step::Encoder(name) => match name.parse::<VideoCodec>() {
                Ok(codec) => {
                    if !s.choose_encoder(codec) {
                        self.log.line(&format!("encoder {name} is not available"));
                    }
                }
                Err(e) => self.log.line(&e),
            },
            Step::Advanced(id, value) => {
                if let Some(v) = &mut s.settings.video {
                    v.advanced.insert(id.clone(), value.clone());
                    s.settings.preset = None;
                    s.advanced_extra = extra_text_of(v);
                }
            }
            Step::AdvancedOff(id) => {
                if let Some(v) = &mut s.settings.video {
                    v.advanced.remove(id);
                    s.settings.preset = None;
                    s.advanced_extra = extra_text_of(v);
                }
            }
            Step::AdvancedSection(open) => s.advanced_open = Some(*open),
            Step::TestSettings => app.act(UiAction::TestSettings),
            Step::WaitTest => {
                if matches!(s.settings_test, TestState::Testing) {
                    return false;
                }
                let line = match &s.settings_test {
                    TestState::Done {
                        outcome: Ok(()), ..
                    } => "works".to_owned(),
                    TestState::Done {
                        outcome: Err(why), ..
                    } => format!("refused: {why}"),
                    _ => "not tested".to_owned(),
                };
                self.log.line(&format!("test settings: {line}"));
            }
            Step::Screenshot(path) => return self.screenshot(ctx, path, frames),
            Step::WindowSize(w, h) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(*w, *h)))
            }
            Step::Start => {
                app.act(UiAction::Start);
                self.log
                    .line(&format!("start -> {}", job_text(&app.state.job)));
            }
            Step::Cancel => {
                self.log.cancel_requested();
                app.act(UiAction::Cancel);
            }
            Step::Resume => app.act(UiAction::Resume),
            Step::WaitEncoding(f) => {
                return match &s.job {
                    JobStatus::Running { progress, .. } => {
                        progress.fraction(FooterStage::Encoding) >= *f
                    }
                    _ => true,
                };
            }
            Step::WaitIdle => {
                if s.is_running() {
                    return false;
                }
                let line = job_text(&s.job);
                self.log.line(&format!("idle: {line}"));
            }
            Step::DumpSettings => {
                let json = serde_json::to_string(&s.settings).unwrap_or_default();
                self.log.line(&format!("settings: {json}"));
            }
            Step::Sleep(secs) => return waited >= *secs,
            Step::Quit => {
                self.log.line("quit");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        true
    }

    /// Waits a few frames so the last change is drawn, captures, then
    /// waits for the file.
    fn screenshot(&mut self, ctx: &egui::Context, path: &std::path::Path, frames: u32) -> bool {
        if frames < 3 {
            ctx.request_repaint();
            return false;
        }
        let Some(capture) = &self.capture else {
            self.capture = Some(request(ctx, path.to_path_buf()));
            return false;
        };
        let done = capture.lock().ok().and_then(|mut c| c.take());
        let Some(result) = done else {
            ctx.request_repaint();
            return false;
        };
        self.capture = None;
        self.log
            .line(&format!("screenshot {}: {result:?}", path.display()));
        true
    }
}

fn job_text(job: &JobStatus) -> String {
    match job {
        JobStatus::Idle => "idle".to_owned(),
        JobStatus::Running { .. } => "running".to_owned(),
        JobStatus::Finished(s) => format!("finished {s:?}"),
        JobStatus::Failed(e) => format!("failed: {}", e.replace('\n', " | ")),
        JobStatus::Cancelled => "cancelled".to_owned(),
    }
}
