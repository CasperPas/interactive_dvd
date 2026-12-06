//! Executes one script step against the live player, polling waits.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use super::script_nav_waits::nav_step;
use super::script_step::{RUN_TOKEN, ScriptStep};
use super::script_step_state::{Progress, ScriptOutput, StepState, WAIT_LIMIT, wait_done};
use crate::dvd::DvdRuntime;
use crate::input::{KeyContext, PlayerCommand, command_for_key};
use crate::mpv::MpvPlayer;
use crate::plog;
use crate::session::Session;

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
                "aid {} sid {} pause {} volume {} mute {}",
                track("aid"),
                track("sid"),
                track("pause"),
                track("volume"),
                track("mute")
            );
            plog!("script", "{text} [time-pos {time}; {tracks}; {status:?}]");
            Progress::Done
        }
        ScriptStep::Input(input) => {
            let input = input.clone();
            wait_done(state, now, cx.out, |done| ScriptOutput::Input(input, done))
        }
        ScriptStep::MeasureFrames(d) => {
            let d = *d;
            wait_done(state, now, cx.out, |done| {
                ScriptOutput::MeasureFrames(d, done)
            })
        }
        ScriptStep::Backdrop(mode) => {
            cx.out.push(ScriptOutput::Backdrop(*mode));
            Progress::Done
        }
        ScriptStep::Quit => {
            cx.out.push(ScriptOutput::Quit);
            Progress::Done
        }
        ScriptStep::Sleep(_) => Progress::Done,
    }
}
