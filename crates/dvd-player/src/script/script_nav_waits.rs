//! Navigation steps and their waits: cell ends, stills, and advancing
//! until buttons or a title cell are reached.

use std::time::{Duration, Instant};

use dvd_core::trace::Step;
use dvd_core::vm::{Domain, Event, Playback};

use super::script_step_state::{Progress, StepState};
use crate::dvd::DvdRuntime;
use crate::mpv::MpvPlayer;

/// Seconds before a cell's end that a scripted wait skips to.
const TAIL_LEAD: f64 = 1.0;
/// Longest a single cell end or still may take.
const WAIT_LIMIT: Duration = Duration::from_secs(60);
const WAIT_BUTTONS_LIMIT: usize = 64;
const WAIT_TITLE_LIMIT: usize = 256;

pub(super) fn nav_step(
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
