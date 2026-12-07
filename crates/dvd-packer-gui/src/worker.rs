//! Worker threads: disc parsing, the ffmpeg probe and the pack itself run
//! off the UI thread and report over one channel; every message wakes
//! the window with a repaint request.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use dvd_transcode::encoder_options::validate_advanced;
use dvd_transcode::encoder_probe::probe_settings;
use dvd_transcode::{
    CancelToken, EventSender, FfmpegTools, PackEvent, PackJob, PackOptions, PackSummary,
    TranscodeError, Verdict, VideoSettings,
};

use crate::loaded_data::{LoadedDisc, ToolsInfo};

/// A report from a worker.
#[derive(Debug)]
pub enum WorkerMessage {
    DiscLoaded {
        path: PathBuf,
        result: Result<Box<LoadedDisc>, String>,
    },
    /// The ffmpeg check started by request number `request` (see `AppState::tools_request`).
    ToolsProbed {
        request: u64,
        result: Result<Box<ToolsInfo>, String>,
    },
    Pack(PackEvent),
    PackFinished(Result<PackSummary, TranscodeError>),
    /// Result of "Test settings" for the settings that were tested.
    SettingsTested {
        settings: VideoSettings,
        outcome: Result<(), String>,
    },
}

/// The running pack: its cancel token and thread.
#[derive(Debug)]
struct RunningPack {
    cancel: CancelToken,
    thread: JoinHandle<()>,
}

/// Owner of the worker threads and the channel they report on.
#[derive(Debug)]
pub struct Worker {
    tx: Sender<WorkerMessage>,
    rx: Receiver<WorkerMessage>,
    wake: eframe::egui::Context,
    pack: Option<RunningPack>,
    /// Stops the encoder detection and "Test settings" runs (ffmpeg is killed).
    detect_cancel: CancelToken,
    /// Threads of detection and "Test settings" runs; joined on shutdown.
    detection: Vec<JoinHandle<()>>,
}

impl Worker {
    pub fn new(wake: eframe::egui::Context) -> Self {
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            wake,
            pack: None,
            detect_cancel: CancelToken::new(),
            detection: Vec::new(),
        }
    }

    /// Runs `work` on a new thread and sends its message when done.
    fn spawn(&self, work: impl FnOnce() -> WorkerMessage + Send + 'static) {
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work());
            wake.request_repaint();
        });
    }

    /// Like [`Self::spawn`], for work that ends when the window closes: the
    /// thread is kept so shutdown can wait for it.
    fn spawn_detection(
        &mut self,
        work: impl FnOnce(&CancelToken) -> WorkerMessage + Send + 'static,
    ) {
        self.detection.retain(|t| !t.is_finished());
        let (tx, wake, cancel) = (
            self.tx.clone(),
            self.wake.clone(),
            self.detect_cancel.clone(),
        );
        self.detection.push(std::thread::spawn(move || {
            let _ = tx.send(work(&cancel));
            wake.request_repaint();
        }));
    }

    /// "Test settings": the options are checked against the encoder and a
    /// test encode of these settings runs, as Start does before a pack.
    pub fn test_settings(&mut self, tools: FfmpegTools, settings: VideoSettings) {
        self.spawn_detection(move |cancel| {
            let outcome = run_settings_test(tools, &settings, cancel);
            WorkerMessage::SettingsTested { settings, outcome }
        });
    }

    pub fn load_disc(&self, path: PathBuf) {
        self.spawn(move || WorkerMessage::DiscLoaded {
            result: LoadedDisc::load(&path).map(Box::new),
            path,
        });
    }

    pub fn probe_tools(&mut self, ffmpeg: Option<PathBuf>, request: u64) {
        self.spawn_detection(move |cancel| {
            let result = ToolsInfo::probe(ffmpeg.as_deref(), cancel).map(Box::new);
            WorkerMessage::ToolsProbed { request, result }
        });
    }

    pub fn is_packing(&self) -> bool {
        self.pack.as_ref().is_some_and(|p| !p.thread.is_finished())
    }

    /// Starts a pack; its events and result arrive as messages.
    pub fn start_pack(&mut self, options: PackOptions) {
        let cancel = CancelToken::new();
        let (events_tx, events_rx) = channel::<PackEvent>();
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        let forward = std::thread::spawn(move || {
            for event in events_rx {
                if tx.send(WorkerMessage::Pack(event)).is_err() {
                    break;
                }
                wake.request_repaint();
            }
        });
        let (tx, wake, token) = (self.tx.clone(), self.wake.clone(), cancel.clone());
        let thread = std::thread::spawn(move || {
            let events = EventSender::new(events_tx);
            let result = PackJob::new(options).run(&events, &token);
            drop(events);
            // Every event is forwarded before the result.
            let _ = forward.join();
            let _ = tx.send(WorkerMessage::PackFinished(result));
            wake.request_repaint();
        });
        self.pack = Some(RunningPack { cancel, thread });
    }

    /// Asks the running pack to stop (ffmpeg is killed by the job).
    pub fn cancel_pack(&self) {
        if let Some(p) = &self.pack {
            p.cancel.cancel();
        }
    }

    /// Messages received so far.
    pub fn poll(&self) -> Vec<WorkerMessage> {
        self.rx.try_iter().collect()
    }

    /// Cancels the running pack and any detection or settings test, and waits
    /// for them, so no ffmpeg outlives the window.
    pub fn shutdown(&mut self) {
        self.detect_cancel.cancel();
        if let Some(p) = self.pack.take() {
            p.cancel.cancel();
            let _ = p.thread.join();
        }
        for thread in self.detection.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Checks the options of `settings` against the encoder's own option list,
/// then runs a test encode of them. The message is the reason it failed.
fn run_settings_test(
    mut tools: FfmpegTools,
    settings: &VideoSettings,
    cancel: &CancelToken,
) -> Result<(), String> {
    let codec = settings.codec;
    tools
        .read_encoder_options(codec)
        .map_err(|e| e.to_string())?;
    validate_advanced(settings, tools.encoder_option_names(codec))?;
    match probe_settings(&tools, settings, cancel).map_err(|e| e.to_string())? {
        Verdict::Usable => Ok(()),
        Verdict::Refused(why) => Err(format!(
            "ffmpeg {} cannot encode with these settings: {why}",
            tools.version
        )),
    }
}
