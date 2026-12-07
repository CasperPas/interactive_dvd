//! Extra ffmpeg options typed by the user (`name=value` lines). Every value
//! is hostile input: a name must be an option the encoder really has, and
//! one that could move keyframes, write files, or duplicate what InterDVD
//! sets is refused. Each accepted option becomes exactly two arguments (a
//! dictionary option such as `x265-params` merges into its one argument).

use std::collections::{BTreeMap, BTreeSet};

use crate::encode_settings::VideoCodec;
use crate::encoder_options::EXTRA_PREFIX;
use crate::encoder_param_allow_list::allowed_dictionary;
use crate::encoder_reserved_names::ReservedNames;
use crate::extra_option_refusals::{GENERIC_OPTIONS, normalize, refusal_reason};

/// Longest value accepted, in characters.
const MAX_VALUE_LEN: usize = 512;

/// The key an extra option is stored under: `ffmpeg:<name>`.
pub fn extra_key(name: &str) -> String {
    format!("{EXTRA_PREFIX}{name}")
}

/// Checks one extra option. `help` is the set of option names
/// `ffmpeg -h encoder=` lists for the encoder, when it has been read.
///
/// A name InterDVD writes itself is reported as such first. A dictionary
/// option (any name with `param` in it) must be the encoder's own dictionary
/// and only its allowed keys pass ([`check_params`]). Other names pass only
/// when they are not refused by name and, with `help`, the encoder lists them.
pub fn check_extra_option(
    codec: VideoCodec,
    name: &str,
    value: &str,
    help: Option<&BTreeSet<String>>,
) -> Result<(), String> {
    check_name_shape(name)?;
    let norm = normalize(name);
    let reserved = ReservedNames::of(codec);
    if norm.contains("param") {
        return check_dictionary_option(codec, name, value, &reserved);
    }
    if let Some(by) = reserved.flags.get(&norm) {
        return Err(format!(
            "{name} is set by {by}; change that setting instead"
        ));
    }
    if let Some(why) = refusal_reason(&norm) {
        return Err(format!("{name} is refused: {why}"));
    }
    check_value_shape(name, value)?;
    if let Some(listed) = help {
        let known = listed.iter().any(|h| normalize(h) == norm);
        if !known && !GENERIC_OPTIONS.contains(&norm.as_str()) {
            return Err(format!(
                "{name} is not an option of {}: ffmpeg -h encoder={} does not list it",
                codec.name(),
                codec.encoder()
            ));
        }
    }
    Ok(())
}

/// Parses the window's (or a file's) extra options: one `name=value` per
/// line, blank lines ignored. Returns the stored entries (keyed by
/// [`extra_key`]) and one message per bad line; a bad line is left out.
/// Names are checked with [`check_extra_option`] without the encoder's list.
pub fn parse_extra_lines(codec: VideoCodec, text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut problems = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let number = index + 1;
        let Some((name, value)) = line.split_once('=') else {
            problems.push(format!("line {number}: write name=value"));
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.starts_with('-') {
            problems.push(format!(
                "line {number}: write the name without the leading dash"
            ));
            continue;
        }
        if entries.iter().any(|(k, _)| *k == extra_key(name)) {
            problems.push(format!("line {number}: {name} is given twice"));
            continue;
        }
        match check_extra_option(codec, name, value, None) {
            Ok(()) => entries.push((extra_key(name), value.to_owned())),
            Err(why) => problems.push(format!("line {number}: {why}")),
        }
    }
    (entries, problems)
}

/// Option names: letters, digits, `-` and `_`. A `:` (stream specifier such
/// as `b:v`) and a leading dash are refused.
fn check_name_shape(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("an extra option needs a name".into());
    }
    if name.contains(':') {
        return Err(format!(
            "{name} has a stream specifier; write the name alone (the option applies to the video)"
        ));
    }
    if name.starts_with('-') {
        return Err(format!("{name}: write the name without the leading dash"));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("{name:?} is not an option name"));
    }
    Ok(())
}

/// Values: non-empty, short, no control characters, not starting with a
/// dash (it would read as another option).
fn check_value_shape(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err(format!("{name} needs a value"));
    }
    if value.len() > MAX_VALUE_LEN {
        return Err(format!(
            "the value of {name} is longer than {MAX_VALUE_LEN} characters"
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("the value of {name} has a control character"));
    }
    if value.starts_with('-') {
        return Err(format!("the value of {name} starts with a dash"));
    }
    Ok(())
}

/// A dictionary option: only the encoder's own (`svtav1-params` for SVT-AV1,
/// `x265-params`, `x264-params`), and its value passes [`check_params`].
fn check_dictionary_option(
    codec: VideoCodec,
    name: &str,
    value: &str,
    reserved: &ReservedNames,
) -> Result<(), String> {
    let Some((own, keys)) = allowed_dictionary(codec) else {
        return Err(format!(
            "{name} is not a dictionary InterDVD allows for {}",
            codec.name()
        ));
    };
    if name != own {
        return Err(format!(
            "{name} is not a dictionary InterDVD allows for {}; the one it takes is {own}",
            codec.name()
        ));
    }
    let managed = reserved.param_keys.get(own).cloned().unwrap_or_default();
    check_params(own, value, &managed, keys)
}

/// A `key=value:key=value` dictionary: no quotes or backslashes (they could
/// escape the separators), each key and value plain, no key set by InterDVD
/// or an Advanced option (`managed` maps those keys to what sets them), only
/// keys in `allowed` (see [`crate::encoder_param_allow_list`]), and no key
/// twice.
pub fn check_params(
    option: &str,
    value: &str,
    managed: &BTreeMap<String, String>,
    allowed: &[(&str, &str)],
) -> Result<(), String> {
    if value
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | '"' | '\''))
    {
        return Err(format!(
            "{option}: quotes, backslashes and control characters are not allowed"
        ));
    }
    let mut seen = BTreeSet::new();
    for piece in value.split(':') {
        let Some((key, val)) = piece
            .split_once('=')
            .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        else {
            return Err(format!("{option}: {piece:?} is not key=value"));
        };
        if !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "{option}: key {key:?} has characters that are not allowed"
            ));
        }
        if !val
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.,+".contains(c))
        {
            return Err(format!(
                "{option}: value {val:?} of {key} has characters that are not allowed"
            ));
        }
        let norm = normalize(key);
        if let Some(by) = managed.get(&norm) {
            return Err(format!(
                "{option}: {key} is set by {by}; change that setting instead"
            ));
        }
        if !allowed.iter().any(|(allowed_key, _)| *allowed_key == key) {
            return Err(format!(
                "{option}: {key} is not one InterDVD allows for this encoder"
            ));
        }
        if !seen.insert(norm) {
            return Err(format!("{option}: {key} is given twice"));
        }
    }
    Ok(())
}
