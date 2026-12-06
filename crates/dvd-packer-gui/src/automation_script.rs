//! The development script format of `--script`: one command per line,
//! `#` starts a comment. Each command maps onto an action a user can take
//! in the window, or waits for a state the window shows.
//!
//! ```text
//! log <file>                 append status lines to <file>
//! open <path>                open a VIDEO_TS folder or ISO image
//! wait-ready                 wait until the disc is read and ffmpeg checked
//! preset <name>              click a preset (archival-av1, fast-hevc-hardware, ...)
//! quality <n>                set the video quality
//! output <file.mkv>          choose the output file
//! skip-title <n>             tick a title's skip box
//! exclude-track <tag>        untick a track's include box
//! track-audio <tag>=<codec>  pick a per-track audio codec
//! tab <summary|video|audio|structure>
//! expand                     open every Structure section
//! screenshot <file.png>      capture the window
//! start | cancel | resume    the footer buttons
//! wait-encoding <fraction>   wait until encoding has reached the fraction
//! wait-idle                  wait until the pack has ended
//! dump-settings              write the settings as JSON to the log
//! sleep <seconds>
//! quit                       close the window (saves settings)
//! ```

use std::path::PathBuf;

use crate::app_state::Tab;

/// One script command.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Log(PathBuf),
    Open(PathBuf),
    WaitReady,
    Preset(String),
    Quality(u8),
    Output(PathBuf),
    SkipTitle(u8),
    ExcludeTrack(String),
    TrackAudio(String),
    Tab(Tab),
    Expand,
    Screenshot(PathBuf),
    Start,
    Cancel,
    Resume,
    WaitEncoding(f64),
    WaitIdle,
    DumpSettings,
    Sleep(f64),
    Quit,
}

/// Parses a whole script; errors name the line.
pub fn parse_script(text: &str) -> Result<Vec<Step>, String> {
    text.lines()
        .enumerate()
        .filter_map(|(n, line)| {
            let line = line.split('#').next().unwrap_or("").trim();
            (!line.is_empty()).then(|| parse_line(line).map_err(|e| format!("line {}: {e}", n + 1)))
        })
        .collect()
}

fn parse_line(line: &str) -> Result<Step, String> {
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    let arg = arg.trim();
    let need = |what: &str| {
        if arg.is_empty() {
            Err(format!("{cmd} needs {what}"))
        } else {
            Ok(arg.to_owned())
        }
    };
    let number = |what: &str| -> Result<f64, String> {
        need(what)?
            .parse()
            .map_err(|_| format!("{cmd}: {arg:?} is not a number"))
    };
    Ok(match cmd {
        "log" => Step::Log(need("a file")?.into()),
        "open" => Step::Open(need("a path")?.into()),
        "wait-ready" => Step::WaitReady,
        "preset" => Step::Preset(need("a preset name")?),
        "quality" => Step::Quality(number("a value")? as u8),
        "output" => Step::Output(need("a file")?.into()),
        "skip-title" => Step::SkipTitle(number("a title number")? as u8),
        "exclude-track" => Step::ExcludeTrack(need("a track tag")?),
        "track-audio" => Step::TrackAudio(need("TAG=CODEC")?),
        "tab" => Step::Tab(match arg {
            "summary" => Tab::Summary,
            "video" => Tab::Video,
            "audio" => Tab::AudioSubtitles,
            "structure" => Tab::Structure,
            _ => return Err(format!("unknown tab {arg:?}")),
        }),
        "expand" => Step::Expand,
        "screenshot" => Step::Screenshot(need("a file")?.into()),
        "start" => Step::Start,
        "cancel" => Step::Cancel,
        "resume" => Step::Resume,
        "wait-encoding" => Step::WaitEncoding(number("a fraction")?),
        "wait-idle" => Step::WaitIdle,
        "dump-settings" => Step::DumpSettings,
        "sleep" => Step::Sleep(number("seconds")?),
        "quit" => Step::Quit,
        _ => return Err(format!("unknown command {cmd:?}")),
    })
}
