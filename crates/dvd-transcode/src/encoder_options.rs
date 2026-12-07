//! Advanced encoder options: checked before a pack, and turned into ffmpeg
//! arguments after the encoder's own quality arguments. An option that is
//! not set adds nothing, so settings without any give the same arguments
//! and encode fingerprint as before the options existed.

use std::collections::BTreeSet;

use crate::encode_settings::VideoSettings;
use crate::encoder_option_spec::Target;
use crate::encoder_option_table::{option_of, options_of};
use crate::extra_encoder_options::check_extra_option;

/// Prefix of the keys of extra ffmpeg options in `VideoSettings::advanced`.
pub const EXTRA_PREFIX: &str = "ffmpeg:";

/// Dictionary options whose `key=value` entries are merged into one argument.
pub const PARAM_OPTIONS: [&str; 3] = ["svtav1-params", "x265-params", "x264-params"];

/// The average bitrate in kbit/s, when the option is set.
pub fn bitrate_kbps(v: &VideoSettings) -> Option<u32> {
    v.advanced.get("bitrate")?.parse().ok()
}

/// Checks every advanced option of `v` against its encoder: the option must
/// belong to the encoder, its value must fit, and extra options must pass
/// [`check_extra_option`]. `help` is the option list `ffmpeg -h encoder=`
/// shows for the encoder, when it has been read.
pub fn validate_advanced(v: &VideoSettings, help: Option<&BTreeSet<String>>) -> Result<(), String> {
    for (key, value) in &v.advanced {
        if let Some(name) = key.strip_prefix(EXTRA_PREFIX) {
            check_extra_option(v.codec, name, value, help)?;
        } else {
            let option = option_of(v.codec, key).ok_or_else(|| {
                format!(
                    "{} has no option {key:?}; see --list-encoder-options {}",
                    v.codec.name(),
                    v.codec.name()
                )
            })?;
            option.check_value(value)?;
        }
    }
    if v.advanced.contains_key("maxrate") && !v.advanced.contains_key("bitrate") {
        return Err("Maximum rate needs an average bitrate".into());
    }
    Ok(())
}

/// The arguments of the advanced options: flags in the encoder's option
/// order, then extra options (sorted by name), then the dictionary options
/// (one argument each). `frames_per_second` turns keyframe seconds into
/// `-g` frames. The caller merges dictionary arguments that an encoder
/// already writes (see [`crate::ffmpeg_command::video_codec_args_at`]).
pub fn advanced_args(v: &VideoSettings, frames_per_second: f64) -> Vec<String> {
    let mut args = Vec::new();
    let mut params: Vec<(String, Vec<String>)> = Vec::new();
    for option in options_of(v.codec) {
        let Some(value) = v.advanced.get(option.id) else {
            continue;
        };
        match option.target {
            Target::Flag(flag) => args.extend([format!("-{flag}"), value.clone()]),
            Target::Param { option, key } => {
                push_param(&mut params, option, format!("{key}={value}"));
            }
            Target::MaxRate => {
                let kbps: u64 = value.parse().unwrap_or(0);
                args.extend([
                    "-maxrate".to_owned(),
                    format!("{kbps}k"),
                    "-bufsize".to_owned(),
                    format!("{}k", kbps * 2),
                ]);
            }
            Target::KeyframeSeconds => {
                let seconds: f64 = value.parse().unwrap_or(0.0);
                let frames = (seconds * frames_per_second).round().max(1.0) as u64;
                args.extend(["-g".to_owned(), frames.to_string()]);
            }
            // Written with the quality arguments of the encoder (see encoder_arguments).
            Target::Bitrate => {}
        }
    }
    for (key, value) in &v.advanced {
        let Some(name) = key.strip_prefix(EXTRA_PREFIX) else {
            continue;
        };
        if PARAM_OPTIONS.contains(&name) {
            push_param(&mut params, name, value.clone());
        } else {
            args.extend([format!("-{name}"), value.clone()]);
        }
    }
    for (name, pieces) in params {
        args.extend([format!("-{name}"), pieces.join(":")]);
    }
    args
}

/// Adds one `key=value` piece to the dictionary option `option`.
fn push_param(params: &mut Vec<(String, Vec<String>)>, option: &str, piece: String) {
    match params.iter_mut().find(|(name, _)| name == option) {
        Some((_, pieces)) => pieces.push(piece),
        None => params.push((option.to_owned(), vec![piece])),
    }
}
