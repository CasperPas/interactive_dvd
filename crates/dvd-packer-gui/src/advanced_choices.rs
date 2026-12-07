//! The Advanced section's choices, kept apart from drawing: the options of
//! the current encoder, the Extra options text, what each encoder kept while
//! the window was open, and the result of the last "Test settings".

use std::collections::BTreeMap;

use dvd_transcode::encoder_options::EXTRA_PREFIX;
use dvd_transcode::extra_encoder_options::parse_extra_lines;
use dvd_transcode::{VideoCodec, VideoSettings};

/// What the window keeps for an encoder that is not the current one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StashedChoices {
    pub advanced: BTreeMap<String, String>,
    pub extra_text: String,
}

/// The last "Test settings" request and its result.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TestState {
    #[default]
    NotTested,
    Testing,
    /// The settings that were tested and the probe's outcome.
    Done {
        settings: VideoSettings,
        outcome: Result<(), String>,
    },
}

impl TestState {
    /// The outcome for `current` settings: only a test of exactly these settings counts.
    pub fn outcome_for(&self, current: &VideoSettings) -> Option<&Result<(), String>> {
        match self {
            Self::Done { settings, outcome } if settings == current => Some(outcome),
            _ => None,
        }
    }
}

/// The Extra options text of the settings: one `name=value` line per extra option.
pub fn extra_text_of(v: &VideoSettings) -> String {
    v.advanced
        .iter()
        .filter_map(|(key, value)| {
            key.strip_prefix(EXTRA_PREFIX)
                .map(|name| format!("{name}={value}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Replaces the extra options of `v` with the lines of `text`. Returns one
/// message per bad line; the good lines are kept.
pub fn set_extra_text(v: &mut VideoSettings, text: &str) -> Vec<String> {
    v.advanced.retain(|key, _| !key.starts_with(EXTRA_PREFIX));
    let (entries, problems) = parse_extra_lines(v.codec, text);
    v.advanced.extend(entries);
    problems
}

/// The messages for the lines of `text` that cannot be used with `codec`.
pub fn extra_problems(codec: VideoCodec, text: &str) -> Vec<String> {
    parse_extra_lines(codec, text).1
}

/// Makes `to` the encoder of `v`. The choices of the encoder being left go to
/// `stash`; those kept for `to` come back (none when it has not been used).
pub fn switch_encoder(
    v: &mut VideoSettings,
    extra_text: &mut String,
    stash: &mut BTreeMap<VideoCodec, StashedChoices>,
    to: VideoCodec,
) {
    if v.codec == to {
        return;
    }
    stash.insert(
        v.codec,
        StashedChoices {
            advanced: std::mem::take(&mut v.advanced),
            extra_text: std::mem::take(extra_text),
        },
    );
    v.codec = to;
    let kept = stash.remove(&to).unwrap_or_default();
    v.advanced = kept.advanced;
    *extra_text = kept.extra_text;
}

/// Switches the rate control: an average bitrate (with `maxrate` dropped
/// when it goes away) or constant quality.
pub fn set_bitrate_mode(v: &mut VideoSettings, average: bool, default_kbps: &str) {
    if average {
        v.advanced
            .entry("bitrate".to_owned())
            .or_insert_with(|| default_kbps.to_owned());
    } else {
        v.advanced.remove("bitrate");
        v.advanced.remove("maxrate");
    }
}

/// Clears every advanced option and the Extra options text.
pub fn reset(v: &mut VideoSettings, extra_text: &mut String) {
    v.advanced.clear();
    extra_text.clear();
}

/// Takes `codec` as the encoder of `v`, with its defaults: the speed preset
/// of the encoder, a quality inside its range, and 10-bit only when the
/// encoder can do it. The advanced options of the encoder being left are
/// kept (see [`switch_encoder`]).
pub fn take_codec(
    v: &mut VideoSettings,
    codec: VideoCodec,
    ten_bit_ok: &[VideoCodec],
    extra_text: &mut String,
    stash: &mut BTreeMap<VideoCodec, StashedChoices>,
) {
    switch_encoder(v, extra_text, stash, codec);
    v.preset = codec.default_preset().to_owned();
    if let Some(q) = codec.spec().quality {
        v.quality = v.quality.clamp(q.min, q.max);
    }
    if !ten_bit_ok.contains(&codec) {
        v.ten_bit = false;
    }
}
