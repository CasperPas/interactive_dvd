//! Player scripts: the scenario steps of `dvd_core::trace` plus steps
//! that drive the live player.
//!
//! | Step | Meaning |
//! |---|---|
//! | scenario steps (`start`, `wait-*`, `select <n>`, `activate`, arrows, `menu <kind>`, `resume`, `next-chapter`, ...) | as in `dvd_core::trace`; waits let the real cell or still end (long cells are skipped to their last second first) |
//! | `sleep <ms>` | wait |
//! | `key <name>` | press a key (egui key name, for example `Enter`, `ArrowDown`, `M`) through the keymap |
//! | `hover <x> <y>`, `click <x> <y>` | pointer at video storage pixel `(x, y)`, through the window mapping and hit test |
//! | `hover-button <n>`, `click-button <n>` | pointer at the centre of button `n` of the set on screen |
//! | `seek <seconds>` | user seek by that many seconds (through the seek guard) |
//! | `capture <name>` | window image (video, overlay; no HUD if hidden) to `<capture-dir>/<name>.png`; `{run}` in the name becomes the run label |
//! | `screenshot <name>` | decoded video frame from mpv to `<capture-dir>/<name>.png` (`{run}` as above) |
//! | `play-cell <unit> [lead]` | cell-end check outside navigation: play the last `lead` (default 1.5) seconds of a timeline unit and stop at its end |
//! | `pointer <fx> <fy>` | move the pointer to a fraction of the window (wakes the controls) |
//! | `click-control <name>` | click an on-screen control by name (`play-pause`, `root-menu`, `audio-menu`, `audio-menu-item-2`, ...; see `ui::control_targets`) as real pointer input |
//! | `scroll <x> <y> [shift]` | wheel notches over the video (`y` > 0: wheel up; `x` > 0: content right; `shift`: Shift held) |
//! | `drop <path>` | drop a file on the window |
//! | `measure-frames <ms>` | repaint continuously for that long, then log frame times |
//! | `backdrop <auto\|blur\|flat>` | how the controls' backdrop is drawn |
//! | `log <text>` | write a log line (with time, tracks, volume and runtime status) |
//! | `quit` | close the player |

use std::time::Duration;

use clap::ValueEnum;
use dvd_core::trace::{Step, parse_scenario};
use eframe::egui::Key;

use super::input_injection::ScriptInput;
use crate::ui::backdrop_blur::BackdropMode;

/// Replaced by the run label in capture and screenshot names.
pub const RUN_TOKEN: &str = "{run}";

/// One script step.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptStep {
    Nav(Step),
    Sleep(Duration),
    Key(Key),
    Hover(f32, f32),
    Click(f32, f32),
    HoverButton(u8),
    ClickButton(u8),
    Seek(f64),
    Capture(String),
    Screenshot(String),
    PlayCell(String, f64),
    Input(ScriptInput),
    MeasureFrames(Duration),
    Backdrop(BackdropMode),
    Log(String),
    Quit,
}

/// A step with its 1-based source line.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptLine {
    pub line: usize,
    pub step: ScriptStep,
}

/// A parsed script.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub name: String,
    pub steps: Vec<ScriptLine>,
}

/// Parses script text; `name` labels errors, runs and trace files.
pub fn parse_script(name: &str, text: &str) -> Result<Script, String> {
    let mut steps = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let content = raw.split('#').next().unwrap_or("").trim();
        if content.is_empty() {
            continue;
        }
        let step =
            parse_line(name, content).map_err(|e| format!("script {name}, line {}: {e}", i + 1))?;
        steps.push(ScriptLine { line: i + 1, step });
    }
    let branches = steps
        .iter()
        .filter(|s| s.step == ScriptStep::Nav(Step::ForEachButton))
        .count();
    if branches > 1 {
        return Err(format!(
            "script {name}: only one for-each-button per script"
        ));
    }
    Ok(Script {
        name: name.to_owned(),
        steps,
    })
}

fn parse_line(name: &str, content: &str) -> Result<ScriptStep, String> {
    let words: Vec<&str> = content.split_whitespace().collect();
    let arg = |i: usize| {
        words
            .get(i)
            .copied()
            .ok_or_else(|| format!("{} needs {} argument(s)", words[0], i))
    };
    let num = |i: usize| -> Result<f32, String> {
        arg(i)?
            .parse()
            .map_err(|_| format!("{:?} is not a number", words[i]))
    };
    // A fraction of the window, 0..=1.
    let fraction = |i: usize| -> Result<f32, String> {
        let v = num(i)?;
        (0.0..=1.0)
            .contains(&v)
            .then_some(v)
            .ok_or_else(|| format!("{v} is not a window fraction (0..1)"))
    };
    let button = |i: usize| -> Result<u8, String> {
        arg(i)?
            .parse()
            .map_err(|_| format!("{:?} is not a button number", words[i]))
    };
    let rest = || words[1..].join(" ");
    Ok(match words[0] {
        "sleep" => ScriptStep::Sleep(Duration::from_millis(num(1)? as u64)),
        "key" => ScriptStep::Key(
            Key::from_name(arg(1)?).ok_or_else(|| format!("unknown key {:?}", words[1]))?,
        ),
        "hover" => ScriptStep::Hover(num(1)?, num(2)?),
        "click" => ScriptStep::Click(num(1)?, num(2)?),
        "hover-button" => ScriptStep::HoverButton(button(1)?),
        "click-button" => ScriptStep::ClickButton(button(1)?),
        "seek" => ScriptStep::Seek(f64::from(num(1)?)),
        "capture" => ScriptStep::Capture(file_stem(arg(1)?)?),
        "screenshot" => ScriptStep::Screenshot(file_stem(arg(1)?)?),
        "play-cell" => ScriptStep::PlayCell(
            arg(1)?.to_owned(),
            words.get(2).map_or(Ok(1.5), |_| num(2).map(f64::from))?,
        ),
        "pointer" => ScriptStep::Input(ScriptInput::Pointer {
            fx: fraction(1)?,
            fy: fraction(2)?,
        }),
        "click-control" => ScriptStep::Input(ScriptInput::ClickControl(arg(1)?.to_owned())),
        "scroll" => ScriptStep::Input(ScriptInput::Scroll {
            x: num(1)?,
            y: num(2)?,
            shift: words.get(3) == Some(&"shift"),
        }),
        "drop" => ScriptStep::Input(ScriptInput::Drop(rest().into())),
        "measure-frames" => ScriptStep::MeasureFrames(Duration::from_millis(num(1)? as u64)),
        "backdrop" => ScriptStep::Backdrop(
            BackdropMode::from_str(arg(1)?, true)
                .map_err(|_| format!("unknown backdrop {:?}", words[1]))?,
        ),
        "log" => ScriptStep::Log(rest()),
        "quit" => ScriptStep::Quit,
        _ => {
            let scenario = parse_scenario(name, content).map_err(|e| e.message)?;
            ScriptStep::Nav(scenario.steps.first().ok_or("empty step")?.step)
        }
    })
}

/// A capture name: letters, digits, `-`, `_`, `.` and `{run}` only (no paths).
fn file_stem(name: &str) -> Result<String, String> {
    let plain = name.replace(RUN_TOKEN, "run");
    let ok = !plain.is_empty()
        && plain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if ok && !name.starts_with('.') {
        Ok(name.to_owned())
    } else {
        Err(format!("{name:?} is not a plain file name"))
    }
}
