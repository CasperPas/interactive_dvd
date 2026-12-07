//! Typed progress of a pack, sent over a channel (the CLI prints it, the GUI
//! draws it), and the token that cancels a running pack.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

/// Pipeline stage, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackStage {
    /// Reading the IFO files and applying structure options.
    Parsing,
    /// Walking the VOBs into the work directory, rendering overlays.
    Extracting,
    /// ffmpeg encodes per segment.
    Encoding,
    /// Joining segments and measuring cell timestamps.
    Measuring,
    /// Audio/subtitle tracks, chapters, manifest and the final mux.
    Muxing,
    /// Reading the finished file back.
    Verifying,
}

/// One progress report.
#[derive(Debug, Clone, PartialEq)]
pub enum PackEvent {
    Stage(PackStage),
    /// A line worth showing (plans, consistency checks, measurements).
    Info(String),
    Warning(String),
    /// Extraction progress of one domain.
    Extract {
        domain: String,
        sectors_done: u64,
        sectors_total: u64,
        /// The span was skipped because an earlier run finished it.
        resumed: bool,
    },
    /// The segments the pack encodes (or reuses), with their source
    /// duration in seconds, in disc order; sent once before encoding.
    EncodePlan {
        segments: Vec<(String, f64)>,
    },
    /// A segment finished by an earlier run with the same settings.
    SegmentResumed {
        segment: String,
    },
    /// ffmpeg started on a segment of `seconds` source duration.
    SegmentStarted {
        segment: String,
        seconds: f64,
    },
    /// ffmpeg progress inside a segment.
    Encode {
        segment: String,
        done_seconds: f64,
        total_seconds: f64,
        fps: Option<f64>,
        speed: Option<f64>,
    },
    SegmentFinished {
        segment: String,
        elapsed_seconds: f64,
    },
    /// Progress of the final mux over the output timeline.
    Mux {
        done_seconds: f64,
        total_seconds: f64,
    },
}

/// Where events go. Sending never fails the pack: a dropped receiver only
/// means nobody listens any more.
#[derive(Debug, Clone)]
pub struct EventSender(Sender<PackEvent>);

impl EventSender {
    pub fn new(tx: Sender<PackEvent>) -> Self {
        Self(tx)
    }

    pub fn send(&self, event: PackEvent) {
        let _ = self.0.send(event);
    }

    pub fn info(&self, line: impl Into<String>) {
        self.send(PackEvent::Info(line.into()));
    }

    pub fn warning(&self, line: impl Into<String>) {
        self.send(PackEvent::Warning(line.into()));
    }
}

/// Shared cancel flag; clones refer to the same flag. A [`child`] token
/// also counts as cancelled once its parent is.
///
/// [`child`]: CancelToken::child
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
    parent: Option<Box<CancelToken>>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    /// A token cancelled by its own [`cancel`](Self::cancel) or by this
    /// one's; cancelling the child leaves this token untouched.
    pub fn child(&self) -> Self {
        Self {
            flag: Arc::default(),
            parent: Some(Box::new(self.clone())),
        }
    }

    /// Asks the pack to stop: running ffmpeg processes are killed, partial
    /// files are left as `.part` and redone by the next run.
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst) || self.parent.as_ref().is_some_and(|p| p.is_cancelled())
    }

    /// `Err(Cancelled)` once cancelled.
    pub fn check(&self) -> crate::Result<()> {
        if self.is_cancelled() {
            Err(crate::TranscodeError::Cancelled)
        } else {
            Ok(())
        }
    }
}
