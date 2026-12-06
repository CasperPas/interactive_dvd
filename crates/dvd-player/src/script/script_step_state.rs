//! What a running script step hands to the app ([`ScriptOutput`]) and the
//! wait state the step keeps between frames.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use super::input_injection::{Completion, ScriptInput};
use crate::input::PlayerCommand;
use crate::ui::backdrop_blur::BackdropMode;

/// Longest a cell-end check, capture or scripted input may take.
pub(super) const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// What the app must do for the script.
#[derive(Debug, Clone)]
pub enum ScriptOutput {
    Command(PlayerCommand),
    /// Pointer at video storage pixel `(x, y)`; `click` or hover.
    Pointer {
        x: f32,
        y: f32,
        click: bool,
    },
    /// Window capture to this path; the flag is set once written.
    Capture(PathBuf, Arc<AtomicBool>),
    /// Pointer, wheel or drop input for the window (through egui).
    Input(ScriptInput, Completion),
    /// Repaint continuously for this long, then log frame times.
    MeasureFrames(Duration, Completion),
    Backdrop(BackdropMode),
    Quit,
}

/// Wait state of the step being executed.
#[derive(Debug, Clone)]
pub(crate) enum StepState {
    Until(Instant),
    CellEnd {
        ends: u64,
        deadline: Instant,
    },
    Still {
        deadline: Instant,
    },
    Advance {
        done: usize,
        inner: Option<Box<StepState>>,
    },
    Flag(Arc<AtomicBool>, Instant),
    Done(Completion, Instant),
}

pub(crate) enum Progress {
    Done,
    Pending,
    Failed(String),
}

/// Emits an output carrying a completion, then waits for it.
pub(super) fn wait_done(
    state: &mut Option<StepState>,
    now: Instant,
    out: &mut Vec<ScriptOutput>,
    make: impl FnOnce(Completion) -> ScriptOutput,
) -> Progress {
    match state {
        None => {
            let done = Completion::default();
            out.push(make(done.clone()));
            *state = Some(StepState::Done(done, now + WAIT_LIMIT));
            Progress::Pending
        }
        Some(StepState::Done(done, deadline)) => {
            match done.lock().ok().and_then(|mut d| d.take()) {
                Some(Ok(())) => Progress::Done,
                Some(Err(e)) => Progress::Failed(e),
                None if now < *deadline => Progress::Pending,
                None => Progress::Failed("timed out".to_owned()),
            }
        }
        Some(_) => Progress::Failed("bad wait state".to_owned()),
    }
}
