//! Executes one script step against the live player, polling waits.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dvd_core::trace::Step;
use dvd_core::vm::{Domain, Event, Playback};

use super::script_step::{RUN_TOKEN, ScriptStep};
use crate::dvd::DvdRuntime;
use crate::input::{KeyContext, PlayerCommand, command_for_key};
use crate::mpv::MpvPlayer;
use crate::plog;
use crate::session::Session;

/// Seconds before a cell's end that a scripted wait skips to.
const TAIL_LEAD: f64 = 1.0;
/// Longest a single cell end, still or capture may take.
const WAIT_LIMIT: Duration = Duration::from_secs(60);
const WAIT_BUTTONS_LIMIT: usize = 64;
const WAIT_TITLE_LIMIT: usize = 256;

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
    Quit,
}

/// Wait state of the step being executed.
#[derive(Debug, Clone)]
pub(super) enum StepState {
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
}

pub(super) enum Progress {
    Done,
    Pending,
    Failed(String),
}

/// Everything a step may touch.
pub(super) struct StepContext<'a> {
    pub session: &'a mut Session,
    pub mpv: &'a MpvPlayer,
    pub now: Instant,
    pub capture_dir: PathBuf,
    /// Label of the run (file-name safe), for `{run}` in image names.
    pub run_label: String,
    pub out: &'a mut Vec<ScriptOutput>,
}

impl StepContext<'_> {
    fn image_path(&self, name: &str) -> PathBuf {
        self.capture_dir
            .join(format!("{}.png", name.replace(RUN_TOKEN, &self.run_label)))
    }
}

pub(super) fn execute(
    step: &ScriptStep,
    state: &mut Option<StepState>,
    cx: &mut StepContext<'_>,
) -> Progress {
    if let ScriptStep::Sleep(d) = step {
        let until = state.get_or_insert(StepState::Until(cx.now + *d));
        return match until {
            StepState::Until(t) if cx.now < *t => Progress::Pending,
            _ => Progress::Done,
        };
    }
    if cx
        .session
        .runtime()
        .is_some_and(DvdRuntime::activation_pending)
    {
        return Progress::Pending;
    }
    let (session, mpv, now) = (&mut *cx.session, cx.mpv, cx.now);
    match step {
        ScriptStep::Nav(nav) => {
            let Some(rt) = session.runtime_mut() else {
                return Progress::Failed("not an interactive file".to_owned());
            };
            nav_step(*nav, rt, mpv, now, state)
        }
        ScriptStep::Key(key) => {
            let ctx = KeyContext {
                interactive: session.runtime().is_some(),
                buttons_shown: session.runtime().is_some_and(|r| r.overlay().set.is_some()),
            };
            cx.out
                .extend(command_for_key(*key, ctx).map(ScriptOutput::Command));
            Progress::Done
        }
        ScriptStep::Hover(x, y) | ScriptStep::Click(x, y) => {
            let click = matches!(step, ScriptStep::Click(..));
            cx.out.push(ScriptOutput::Pointer {
                x: *x,
                y: *y,
                click,
            });
            Progress::Done
        }
        ScriptStep::HoverButton(n) | ScriptStep::ClickButton(n) => match session.overlay_view() {
            Some(view) => match view.set.buttons.get(usize::from(*n).wrapping_sub(1)) {
                Some(b) => {
                    let [x0, y0, x1, y1] = b.rect.map(f32::from);
                    let (x, y) = ((x0 + x1 + 1.0) / 2.0, (y0 + y1 + 1.0) / 2.0);
                    let click = matches!(step, ScriptStep::ClickButton(_));
                    cx.out.push(ScriptOutput::Pointer { x, y, click });
                    Progress::Done
                }
                None => Progress::Failed(format!("no button {n} on screen")),
            },
            None => Progress::Failed("no buttons on screen".to_owned()),
        },
        ScriptStep::Seek(d) => {
            cx.out
                .push(ScriptOutput::Command(PlayerCommand::SeekBy(*d)));
            Progress::Done
        }
        ScriptStep::Capture(name) => match state {
            None => {
                let flag = Arc::new(AtomicBool::new(false));
                let path = cx.image_path(name);
                cx.out.push(ScriptOutput::Capture(path, Arc::clone(&flag)));
                *state = Some(StepState::Flag(flag, now + WAIT_LIMIT));
                Progress::Pending
            }
            Some(StepState::Flag(flag, _)) if flag.load(Ordering::Acquire) => Progress::Done,
            Some(StepState::Flag(_, deadline)) if now < *deadline => Progress::Pending,
            _ => Progress::Failed("capture not written".to_owned()),
        },
        ScriptStep::Screenshot(name) => {
            let path = cx.image_path(name);
            match mpv.screenshot_video(&path) {
                Ok(()) => Progress::Done,
                Err(e) => Progress::Failed(format!("screenshot: {e}")),
            }
        }
        ScriptStep::PlayCell(unit, lead) => {
            let Some(rt) = session.runtime_mut() else {
                return Progress::Failed("not an interactive file".to_owned());
            };
            match state {
                None if rt.probe_cell(unit, *lead, mpv) => {
                    *state = Some(StepState::CellEnd {
                        ends: rt.stats().cell_ends,
                        deadline: now + WAIT_LIMIT,
                    });
                    Progress::Pending
                }
                None => Progress::Failed(format!("no timeline unit {unit}")),
                Some(StepState::CellEnd { ends, .. }) if rt.stats().cell_ends > *ends => {
                    Progress::Done
                }
                Some(StepState::CellEnd { deadline, .. }) if now < *deadline => Progress::Pending,
                _ => Progress::Failed(format!("{unit} did not stop")),
            }
        }
        ScriptStep::Log(text) => {
            let status = session.runtime().map(|rt| rt.status());
            let time = mpv.time_pos().map_or("-".to_owned(), |t| format!("{t:.3}"));
            let track = |n: &str| mpv.property_text(n).unwrap_or_default();
            let tracks = format!(
                "aid {} sid {} pause {}",
                track("aid"),
                track("sid"),
                track("pause")
            );
            plog!("script", "{text} [time-pos {time}; {tracks}; {status:?}]");
            Progress::Done
        }
        ScriptStep::Quit => {
            cx.out.push(ScriptOutput::Quit);
            Progress::Done
        }
        ScriptStep::Sleep(_) => Progress::Done,
    }
}

fn nav_step(
    step: Step,
    rt: &mut DvdRuntime,
    mpv: &MpvPlayer,
    now: Instant,
    state: &mut Option<StepState>,
) -> Progress {
    match step {
        Step::Event(Event::ButtonActivate) => {
            rt.activate(mpv);
            Progress::Done
        }
        Step::Event(e) => {
            rt.user_event(e, mpv);
            Progress::Done
        }
        Step::WaitCellEnd => wait_cell_end(rt, mpv, now, state),
        Step::WaitStill => wait_still(rt, mpv, now, state),
        Step::WaitButtons => advance_until(rt, mpv, now, state, WAIT_BUTTONS_LIMIT, |rt| {
            rt.vm().state().buttons.is_some()
        }),
        Step::WaitTitle => advance_until(rt, mpv, now, state, WAIT_TITLE_LIMIT, |rt| {
            let s = rt.vm().state();
            s.location.domain == Domain::VtsTitle && s.playback == Playback::Cell
        }),
        Step::ForEachButton => Progress::Done,
    }
}

/// If a cell plays, lets it end (skipping to its last second first).
fn wait_cell_end(
    rt: &mut DvdRuntime,
    mpv: &MpvPlayer,
    now: Instant,
    state: &mut Option<StepState>,
) -> Progress {
    match state {
        None if rt.vm().state().playback == Playback::Cell => {
            *state = Some(StepState::CellEnd {
                ends: rt.stats().cell_ends,
                deadline: now + WAIT_LIMIT,
            });
            rt.skip_to_cell_tail(TAIL_LEAD, mpv);
            Progress::Pending
        }
        None => Progress::Done,
        Some(StepState::CellEnd { ends, deadline }) => {
            let ended = rt.stats().cell_ends > *ends || rt.vm().state().playback != Playback::Cell;
            if ended {
                Progress::Done
            } else if now < *deadline {
                Progress::Pending
            } else {
                Progress::Failed("cell did not end".to_owned())
            }
        }
        Some(_) => Progress::Failed("bad wait state".to_owned()),
    }
}

/// If a still is held, ends it: infinite ones as a user skip, timed ones
/// by waiting for their timeout.
fn wait_still(
    rt: &mut DvdRuntime,
    mpv: &MpvPlayer,
    now: Instant,
    state: &mut Option<StepState>,
) -> Progress {
    let held = match rt.vm().state().playback {
        Playback::Still { seconds } => Some(seconds),
        _ => None,
    };
    match (state.as_ref(), held) {
        (None, Some(255)) => {
            rt.skip_still(mpv);
            Progress::Done
        }
        (None, Some(s)) => {
            *state = Some(StepState::Still {
                deadline: now + Duration::from_secs(u64::from(s)) + WAIT_LIMIT,
            });
            Progress::Pending
        }
        (_, None) => Progress::Done,
        (Some(StepState::Still { deadline }), Some(_)) if now < *deadline => Progress::Pending,
        _ => Progress::Failed("still did not end".to_owned()),
    }
}

/// Ends cells and stills until `goal` holds (at most `limit` of them).
fn advance_until(
    rt: &mut DvdRuntime,
    mpv: &MpvPlayer,
    now: Instant,
    state: &mut Option<StepState>,
    limit: usize,
    goal: impl Fn(&DvdRuntime) -> bool,
) -> Progress {
    let (mut done, mut inner) = match state.take() {
        Some(StepState::Advance { done, inner }) => (done, inner.map(|b| *b)),
        _ => (0, None),
    };
    loop {
        if inner.is_none() && goal(rt) {
            return Progress::Done;
        }
        // A wait in progress continues as the kind it started as.
        let progress = match (&inner, rt.vm().state().playback) {
            (Some(StepState::CellEnd { .. }), _) | (None, Playback::Cell) => {
                wait_cell_end(rt, mpv, now, &mut inner)
            }
            (Some(StepState::Still { .. }), _) | (None, Playback::Still { .. }) => {
                wait_still(rt, mpv, now, &mut inner)
            }
            _ => return Progress::Failed("stopped before the goal".to_owned()),
        };
        match progress {
            Progress::Pending => {
                *state = Some(StepState::Advance {
                    done,
                    inner: inner.map(Box::new),
                });
                return Progress::Pending;
            }
            Progress::Failed(e) => return Progress::Failed(e),
            Progress::Done => {
                inner = None;
                done += 1;
                if done > limit {
                    return Progress::Failed(format!("goal not met after {limit} cell/still ends"));
                }
            }
        }
    }
}
