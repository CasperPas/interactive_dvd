//! Status lines of a scripted run, written to the script's log file with
//! the seconds since the run started: stage changes, segment starts and
//! ends, a few progress samples, warnings, how long a cancel took, and
//! the pack's outcome.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use dvd_transcode::PackEvent;

use crate::worker::WorkerMessage;

#[derive(Debug)]
pub struct AutomationLog {
    file: Option<File>,
    started: Instant,
    encode_events: usize,
    cancel_requested: Option<Instant>,
}

impl Default for AutomationLog {
    fn default() -> Self {
        Self {
            file: None,
            started: Instant::now(),
            encode_events: 0,
            cancel_requested: None,
        }
    }
}

impl AutomationLog {
    pub fn open(&mut self, path: &Path) {
        match File::options().create(true).append(true).open(path) {
            Ok(f) => self.file = Some(f),
            Err(e) => eprintln!("cannot open log {}: {e}", path.display()),
        }
        self.line(&format!("log opened, pid {}", std::process::id()));
    }

    pub fn line(&mut self, text: &str) {
        let line = format!("[{:8.2}s] {text}", self.started.elapsed().as_secs_f64());
        match &mut self.file {
            Some(f) => {
                let _ = writeln!(f, "{line}");
                let _ = f.flush();
            }
            None => println!("{line}"),
        }
    }

    pub fn cancel_requested(&mut self) {
        self.cancel_requested = Some(Instant::now());
        self.line("cancel requested");
    }

    pub fn observe(&mut self, message: &WorkerMessage) {
        match message {
            WorkerMessage::DiscLoaded { path, result } => {
                let outcome = result.as_ref().map(|d| d.badge.line());
                self.line(&format!("disc {}: {outcome:?}", path.display()));
            }
            WorkerMessage::ToolsProbed { result, .. } => {
                let outcome = result.as_ref().map(|t| {
                    let names: Vec<&str> = t.codecs.iter().map(|c| c.name()).collect();
                    format!("{} [{}]", t.tools.version, names.join(", "))
                });
                self.line(&format!("ffmpeg: {outcome:?}"));
            }
            WorkerMessage::Pack(event) => self.event(event),
            WorkerMessage::SettingsTested { outcome, .. } => match outcome {
                Ok(()) => self.line("test settings: works with this encoder"),
                Err(why) => self.line(&format!("test settings: {why}")),
            },
            WorkerMessage::PackFinished(result) => {
                if let Some(at) = self.cancel_requested.take() {
                    self.line(&format!(
                        "pack ended {:.2} s after the cancel request",
                        at.elapsed().as_secs_f64()
                    ));
                }
                self.line(&format!(
                    "pack finished: {result:?} ({} encode progress events)",
                    self.encode_events
                ));
                self.encode_events = 0;
            }
        }
    }

    fn event(&mut self, event: &PackEvent) {
        match event {
            PackEvent::Stage(s) => self.line(&format!("stage {s:?}")),
            PackEvent::Info(l) => self.line(&format!("info: {l}")),
            PackEvent::Warning(l) => self.line(&format!("warning: {l}")),
            PackEvent::EncodePlan { segments } => {
                let secs: f64 = segments.iter().map(|s| s.1).sum();
                self.line(&format!(
                    "encode plan: {} segments, {secs:.1} s",
                    segments.len()
                ));
            }
            PackEvent::SegmentResumed { segment } => self.line(&format!("resumed {segment}")),
            PackEvent::SegmentStarted { segment, seconds } => {
                self.line(&format!("encoding {segment} ({seconds:.1} s)"));
            }
            PackEvent::SegmentFinished {
                segment,
                elapsed_seconds,
            } => self.line(&format!("encoded {segment} in {elapsed_seconds:.1} s")),
            PackEvent::Encode {
                segment,
                done_seconds,
                total_seconds,
                fps,
                ..
            } => {
                self.encode_events += 1;
                if self.encode_events % 50 == 1 {
                    self.line(&format!(
                        "progress {segment} {done_seconds:.1}/{total_seconds:.1} s, fps {fps:?}"
                    ));
                }
            }
            PackEvent::Extract { .. } | PackEvent::Mux { .. } => {}
        }
    }
}
