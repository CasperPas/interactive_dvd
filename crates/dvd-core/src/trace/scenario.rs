//! Scenario scripts: one input step per line (grammar in the [module docs](super)).

use thiserror::Error;

use crate::vm::{Direction, Event, MenuKind};

/// One scenario step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Feed this event to the VM.
    Event(Event),
    /// Deliver `CellEnd` if a cell is playing, else nothing.
    WaitCellEnd,
    /// Deliver `StillEnd` if a still is held, else nothing.
    WaitStill,
    /// End cells and stills until a button set is shown.
    WaitButtons,
    /// End cells and stills until a title-domain cell plays.
    WaitTitle,
    /// Branch point: the rest runs once per button shown here.
    ForEachButton,
}

/// A step with its 1-based source line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenarioStep {
    pub line: usize,
    pub step: Step,
}

/// A parsed scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    pub name: String,
    pub steps: Vec<ScenarioStep>,
}

/// A line that is not a valid step.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("scenario {name}, line {line}: {message}")]
pub struct ScenarioError {
    pub name: String,
    pub line: usize,
    pub message: String,
}

/// Parses scenario text; `name` labels errors and output files.
pub fn parse_scenario(name: &str, text: &str) -> Result<Scenario, ScenarioError> {
    let mut steps = Vec::new();
    let mut branches = 0;
    for (i, raw) in text.lines().enumerate() {
        let content = raw.split('#').next().unwrap_or("").trim();
        if content.is_empty() {
            continue;
        }
        let fail = |message: String| ScenarioError {
            name: name.to_owned(),
            line: i + 1,
            message,
        };
        let step = parse_step(content).map_err(fail)?;
        if step == Step::ForEachButton {
            branches += 1;
            if branches > 1 {
                return Err(fail("only one for-each-button per scenario".to_owned()));
            }
        }
        steps.push(ScenarioStep { line: i + 1, step });
    }
    Ok(Scenario {
        name: name.to_owned(),
        steps,
    })
}

fn parse_step(content: &str) -> Result<Step, String> {
    let mut words = content.split_whitespace();
    let keyword = words.next().unwrap_or_default();
    let arg = words.next();
    if let Some(extra) = words.next() {
        return Err(format!("unexpected {extra:?}"));
    }
    let number = || -> Result<u8, String> {
        let text = arg.ok_or_else(|| format!("{keyword} needs a number"))?;
        text.parse()
            .map_err(|_| format!("{text:?} is not a number 0..255"))
    };
    let no_arg = |step: Step| match arg {
        Some(a) => Err(format!("{keyword} takes no argument, got {a:?}")),
        None => Ok(step),
    };
    match keyword {
        "start" => no_arg(Step::Event(Event::Start)),
        "wait-cell-end" => no_arg(Step::WaitCellEnd),
        "wait-still" => no_arg(Step::WaitStill),
        "wait-buttons" => no_arg(Step::WaitButtons),
        "wait-title" => no_arg(Step::WaitTitle),
        "for-each-button" => no_arg(Step::ForEachButton),
        "nav-timer" => no_arg(Step::Event(Event::NavTimerExpired)),
        "activate" => no_arg(Step::Event(Event::ButtonActivate)),
        "up" => no_arg(Step::Event(Event::Direction(Direction::Up))),
        "down" => no_arg(Step::Event(Event::Direction(Direction::Down))),
        "left" => no_arg(Step::Event(Event::Direction(Direction::Left))),
        "right" => no_arg(Step::Event(Event::Direction(Direction::Right))),
        "resume" => no_arg(Step::Event(Event::Resume)),
        "next-chapter" => no_arg(Step::Event(Event::NextChapter)),
        "prev-chapter" => no_arg(Step::Event(Event::PrevChapter)),
        "select" => Ok(Step::Event(Event::ButtonSelect(number()?))),
        "angle" => Ok(Step::Event(Event::SetAngle(number()?))),
        "audio" => Ok(Step::Event(Event::SetAudio(number()?))),
        "subpicture" => Ok(Step::Event(Event::SetSubpicture(number()?))),
        "menu" => {
            let menu = match arg {
                Some("root") => MenuKind::Root,
                Some("title") => MenuKind::Title,
                Some("audio") => MenuKind::Audio,
                Some("subpicture") => MenuKind::Subpicture,
                Some("angle") => MenuKind::Angle,
                Some("chapter") => MenuKind::Chapter,
                other => return Err(format!("unknown menu {other:?}")),
            };
            Ok(Step::Event(Event::MenuCall(menu)))
        }
        other => Err(format!("unknown step {other:?}")),
    }
}
