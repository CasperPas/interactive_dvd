//! Scripted pointer, wheel and file-drop input, injected into egui's raw
//! input before a frame runs. The window then handles it exactly as input
//! from the mouse or the system: the same hit tests, the same widgets, the
//! same fade and gesture code. A control click is a pointer move to the
//! control's centre followed by a press and a release on later frames.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    DroppedFile, Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, RawInput,
    Rect, TouchPhase, vec2,
};

use crate::ui::control_targets::ControlTargets;

/// Shared result of a scripted input: `None` while pending.
pub type Completion = Arc<Mutex<Option<Result<(), String>>>>;

/// Longest wait for a control to appear on screen.
const CONTROL_WAIT: Duration = Duration::from_secs(3);

/// One scripted input.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptInput {
    /// Pointer to `(fx, fy)` as fractions of the window.
    Pointer { fx: f32, fy: f32 },
    /// Click the named control (see `control_targets::names`).
    ClickControl(String),
    /// Wheel notches over the window centre (`shift`: Shift held).
    Scroll { x: f32, y: f32, shift: bool },
    /// A file dropped on the window.
    Drop(PathBuf),
}

#[derive(Debug)]
struct ScriptedDrop(PathBuf);

impl DroppedFile for ScriptedDrop {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[derive(Debug)]
enum Stage {
    Start,
    /// Waiting for the control to be on screen.
    Find(Instant),
    Press(Pos2),
    Release(Pos2),
}

#[derive(Debug)]
struct Pending {
    input: ScriptInput,
    stage: Stage,
    done: Completion,
}

/// Queue of scripted inputs, one step per frame.
#[derive(Debug, Default)]
pub struct InputInjector {
    queue: VecDeque<Pending>,
}

impl InputInjector {
    pub fn push(&mut self, input: ScriptInput, done: Completion) {
        self.queue.push_back(Pending {
            input,
            stage: Stage::Start,
            done,
        });
    }

    pub fn busy(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Adds this frame's step to `raw`; `area` is the window in points and
    /// `targets` the controls of the last frame.
    pub fn inject(&mut self, raw: &mut RawInput, area: Rect, targets: &ControlTargets) {
        let Some(p) = self.queue.front_mut() else {
            return;
        };
        let at = |fx: f32, fy: f32| area.min + vec2(fx * area.width(), fy * area.height());
        let none = Modifiers::NONE;
        let stage = std::mem::replace(&mut p.stage, Stage::Start);
        let finished = match (&p.input, stage) {
            (ScriptInput::Pointer { fx, fy }, _) => {
                raw.events.push(Event::PointerMoved(at(*fx, *fy)));
                Some(Ok(()))
            }
            (ScriptInput::Scroll { x, y, shift }, _) => {
                raw.events.push(Event::PointerMoved(area.center()));
                raw.events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: vec2(*x, *y),
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Unknown,
                    modifiers: if *shift { Modifiers::SHIFT } else { none },
                });
                Some(Ok(()))
            }
            (ScriptInput::Drop(path), _) => {
                raw.dropped_files.push(Arc::new(ScriptedDrop(path.clone())));
                Some(Ok(()))
            }
            (ScriptInput::ClickControl(name), stage) => {
                let button = |pos: Pos2, pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: none,
                };
                match stage {
                    Stage::Start => {
                        // Any pointer movement wakes the controls first.
                        raw.events.push(Event::PointerMoved(at(0.5, 0.6)));
                        p.stage = Stage::Find(Instant::now() + CONTROL_WAIT);
                        None
                    }
                    Stage::Find(deadline) => match targets.get(name) {
                        Some(r) => {
                            raw.events.push(Event::PointerMoved(r.center()));
                            p.stage = Stage::Press(r.center());
                            None
                        }
                        None if Instant::now() < deadline => {
                            p.stage = Stage::Find(deadline);
                            None
                        }
                        None => Some(Err(format!(
                            "no control {name:?} on screen (have: {})",
                            targets.names().join(", ")
                        ))),
                    },
                    Stage::Press(pos) => {
                        raw.events.push(button(pos, true));
                        p.stage = Stage::Release(pos);
                        None
                    }
                    Stage::Release(pos) => {
                        raw.events.push(button(pos, false));
                        Some(Ok(()))
                    }
                }
            }
        };
        if let Some(result) = finished {
            if let Ok(mut slot) = p.done.lock() {
                *slot = Some(result);
            }
            self.queue.pop_front();
        }
    }
}
