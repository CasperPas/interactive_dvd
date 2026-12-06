//! mpv's event queue as player events: observed properties, file load,
//! seeks and end of file.

use dvd_mpv_sys::{EndFileReason, Mpv, MpvError, MpvEvent, PropertyKind, PropertyValue};

use crate::plog;

/// What the player reacts to.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    /// Playback position in seconds (`None`: no file / unknown).
    TimePos(Option<f64>),
    Duration(Option<f64>),
    Paused(bool),
    /// mpv stopped at the end (file end or the `end` property).
    EofReached(bool),
    /// `track-list` as JSON.
    TrackList(String),
    /// Display size after aspect correction (`dwidth`, `dheight`).
    DisplaySize(Option<i64>, Option<i64>),
    /// Volume in percent.
    Volume(f64),
    Muted(bool),
    /// `chapter-list` as JSON.
    ChapterList(String),
    FileLoaded,
    /// A seek finished and playback continues from the new position.
    PlaybackRestart,
    EndFile(EndFileReason),
    Shutdown,
}

/// Observed properties: (reply id, name, format).
const OBSERVED: [(u64, &str, PropertyKind); 10] = [
    (1, "time-pos", PropertyKind::Double),
    (2, "duration", PropertyKind::Double),
    (3, "pause", PropertyKind::Flag),
    (4, "eof-reached", PropertyKind::Flag),
    (5, "track-list", PropertyKind::String),
    (6, "dwidth", PropertyKind::Int),
    (7, "dheight", PropertyKind::Int),
    (8, "volume", PropertyKind::Double),
    (9, "mute", PropertyKind::Flag),
    (10, "chapter-list", PropertyKind::String),
];

/// Registers the property observers.
pub fn observe_properties(mpv: &Mpv) -> Result<(), MpvError> {
    for (id, name, kind) in OBSERVED {
        mpv.observe_property(id, name, kind)?;
    }
    Ok(())
}

/// Collects queued events without waiting (at most `limit`). `dwidth` and
/// `dheight` arrive separately; the last known pair is reported each time.
/// libmpv log lines kept per component (decoders can repeat one warning
/// for every frame).
const LOG_LINES_PER_PREFIX: u32 = 20;

thread_local! {
    static LOG_COUNTS: std::cell::RefCell<std::collections::HashMap<String, u32>> = Default::default();
}

fn log_libmpv(prefix: &str, level: &str, text: &str) {
    let count = LOG_COUNTS.with_borrow_mut(|m| {
        let c = m.entry(prefix.to_owned()).or_insert(0);
        *c += 1;
        *c
    });
    if count <= LOG_LINES_PER_PREFIX {
        plog!("libmpv", "[{prefix}] {level}: {}", text.trim_end());
    }
    if count == LOG_LINES_PER_PREFIX {
        plog!("libmpv", "[{prefix}] further messages suppressed");
    }
}

pub fn drain(
    mpv: &Mpv,
    display: &mut (Option<i64>, Option<i64>),
    limit: usize,
) -> Vec<PlayerEvent> {
    let mut out = Vec::new();
    for _ in 0..limit {
        let Some(event) = mpv.wait_event(0.0) else {
            break;
        };
        let converted = match event {
            MpvEvent::PropertyChange { name, value, .. } => property(&name, value, display),
            MpvEvent::FileLoaded => Some(PlayerEvent::FileLoaded),
            MpvEvent::PlaybackRestart => Some(PlayerEvent::PlaybackRestart),
            MpvEvent::EndFile { reason, error } => {
                plog!("mpv", "end of file: {reason:?} (error {error})");
                Some(PlayerEvent::EndFile(reason))
            }
            MpvEvent::Shutdown => Some(PlayerEvent::Shutdown),
            MpvEvent::LogMessage {
                prefix,
                level,
                text,
            } => {
                log_libmpv(&prefix, &level, &text);
                None
            }
            _ => None,
        };
        out.extend(converted);
    }
    out
}

fn property(
    name: &str,
    value: PropertyValue,
    display: &mut (Option<i64>, Option<i64>),
) -> Option<PlayerEvent> {
    let double = |v: &PropertyValue| match v {
        PropertyValue::Double(d) => Some(*d),
        _ => None,
    };
    let flag = matches!(value, PropertyValue::Flag(true));
    let int = match value {
        PropertyValue::Int(i) => Some(i),
        _ => None,
    };
    Some(match name {
        "time-pos" => PlayerEvent::TimePos(double(&value)),
        "duration" => PlayerEvent::Duration(double(&value)),
        "pause" => PlayerEvent::Paused(flag),
        "eof-reached" => PlayerEvent::EofReached(flag),
        "track-list" => match value {
            PropertyValue::String(json) => PlayerEvent::TrackList(json),
            _ => return None,
        },
        "chapter-list" => match value {
            PropertyValue::String(json) => PlayerEvent::ChapterList(json),
            _ => return None,
        },
        "volume" => PlayerEvent::Volume(double(&value)?),
        "mute" => PlayerEvent::Muted(flag),
        "dwidth" => {
            display.0 = int;
            PlayerEvent::DisplaySize(display.0, display.1)
        }
        "dheight" => {
            display.1 = int;
            PlayerEvent::DisplaySize(display.0, display.1)
        }
        _ => return None,
    })
}
