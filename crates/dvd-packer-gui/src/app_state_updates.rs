//! How the state changes: worker reports, the structure check, presets.

use std::path::PathBuf;
use std::time::Instant;

use dvd_transcode::{PackEvent, PackSummary, TranscodeError, VideoSettings, check_structure};

use crate::advanced_choices::{TestState, extra_text_of};
use crate::app_state::{AppState, DiscStatus, JobStatus, ToolsStatus};
use crate::loaded_data::ToolsInfo;
use crate::settings_mapping::default_output;
use crate::user_messages::pack_failure;
use crate::worker::WorkerMessage;

/// Lines of pack output kept for the log view.
const LOG_LIMIT: usize = 2000;

impl AppState {
    /// Takes a worker report in.
    pub fn apply(&mut self, message: WorkerMessage, now: Instant) {
        match message {
            WorkerMessage::DiscLoaded { path, result } => {
                if self.source.as_ref() != Some(&path) {
                    return; // a newer source replaced this one
                }
                self.disc = match result {
                    Ok(d) => {
                        if self.output.is_none() {
                            let dir = self.settings.output_dir.clone().unwrap_or_else(home);
                            self.output = Some(default_output(&dir, &d.badge.name));
                            self.output_is_default = true;
                        }
                        DiscStatus::Loaded(d)
                    }
                    Err(e) => DiscStatus::Failed(e),
                };
                self.recheck_structure();
            }
            WorkerMessage::ToolsProbed { request, result } => {
                // A check started before a newer ffmpeg choice is out of date.
                if request == self.tools_request {
                    self.tools_probed(result);
                }
            }
            WorkerMessage::Pack(event) => {
                match &event {
                    PackEvent::Info(l) => self.push_log(l.clone()),
                    PackEvent::Warning(l) => self.push_log(format!("warning: {l}")),
                    _ => {}
                }
                if let JobStatus::Running { progress, .. } = &mut self.job {
                    progress.apply(&event, now);
                }
            }
            WorkerMessage::PackFinished(result) => self.pack_finished(result),
            WorkerMessage::SettingsTested { settings, outcome } => {
                self.settings_test = TestState::Done { settings, outcome };
            }
        }
    }

    /// Makes `video` the settings of the window, with its Extra options text.
    pub fn set_video(&mut self, video: VideoSettings) {
        self.advanced_extra = extra_text_of(&video);
        self.settings.video = Some(video);
    }

    /// The window now uses `ffmpeg` (`None`: the included copy, then PATH).
    /// Returns the request number of the check that must follow; the earlier
    /// check's result and the "Test settings" result are out of date.
    pub fn ffmpeg_changed(&mut self, ffmpeg: Option<PathBuf>) -> u64 {
        self.settings.ffmpeg = ffmpeg;
        self.tools = ToolsStatus::Probing;
        self.tools_request += 1;
        self.settings_test = TestState::NotTested;
        self.tools_request
    }

    fn tools_probed(&mut self, result: Result<Box<ToolsInfo>, String>) {
        match result {
            Ok(info) => {
                let usable = |v: &dvd_transcode::VideoSettings| info.codecs.contains(&v.codec);
                if !self.settings.video.as_ref().is_some_and(usable) {
                    if let Some(old) = &self.settings.video {
                        self.notice = Some(format!(
                            "The encoder {} used last time is not available; switched to a preset.",
                            old.codec.name()
                        ));
                    }
                    if let Some((preset, video)) = info.default_preset() {
                        self.settings.preset = Some(preset.name().to_owned());
                        self.set_video(video);
                    }
                }
                // A saved 10-bit choice the encoder cannot make is dropped, so the
                // window does not show it ticked and disabled.
                if let Some(video) = self.settings.video.as_mut()
                    && video.ten_bit
                    && !info.tools.ten_bit_usable(video.codec)
                {
                    video.ten_bit = false;
                }
                self.tools = ToolsStatus::Ready(info);
            }
            Err(e) => self.tools = ToolsStatus::Failed(e),
        }
    }

    fn pack_finished(&mut self, result: Result<PackSummary, TranscodeError>) {
        self.job = match result {
            Ok(summary) => {
                self.settings.interrupted = None;
                self.push_log(format!("packed {}", summary.output.display()));
                JobStatus::Finished(Box::new(summary))
            }
            Err(TranscodeError::Cancelled) => JobStatus::Cancelled,
            Err(e) => JobStatus::Failed(pack_failure(&e)),
        };
    }

    pub fn push_log(&mut self, line: String) {
        if self.log.len() >= LOG_LIMIT {
            self.log.drain(..LOG_LIMIT / 4);
        }
        self.log.push(line);
    }

    /// Applies the structure options to the loaded disc again.
    pub fn recheck_structure(&mut self) {
        self.structure_check = self
            .loaded()
            .map(|d| check_structure(&d.disc, &self.structure).map_err(|e| e.to_string()));
    }

    /// Takes a preset's settings (per-track audio choices stay, they
    /// belong to the disc); `false` when the preset is not usable.
    pub fn select_preset(&mut self, name: &str) -> bool {
        let found = self.tools().and_then(|t| {
            t.presets
                .iter()
                .find(|(p, _)| p.name() == name)
                .and_then(|(_, s)| s.clone())
        });
        let Some((video, audio)) = found else {
            return false;
        };
        let tracks = std::mem::take(&mut self.settings.audio.track_codecs);
        self.set_video(video);
        self.settings.audio = audio;
        self.settings.audio.track_codecs = tracks;
        self.settings.preset = Some(name.to_owned());
        true
    }
}

fn home() -> PathBuf {
    etcetera::home_dir().unwrap_or_else(|_| PathBuf::from("."))
}
