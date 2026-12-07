//! Track numbers as the muxer wrote them: ffprobe identifies each stream
//! by its `DVD_TRACK` tag, the Matroska track entries (read directly, since
//! ffprobe does not show track numbers) give the number of the entry at the
//! same position. The two lists are checked against each other by type.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::error::{Result, TranscodeError};
use crate::ffmpeg_locator::FfmpegTools;
use crate::job_events::CancelToken;
use crate::matroska_tracks::read_tracks;
use crate::timestamp_probe::probe_json;

/// Track numbers of a muxed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackNumbers {
    pub video: u32,
    /// `DVD_TRACK` tag value -> track number.
    pub tagged: BTreeMap<String, u32>,
    /// Every track number in the file.
    pub all: BTreeSet<u32>,
}

/// Reads the track numbers of `file` (absolute, or relative to `cwd`).
pub fn read_track_numbers(
    tools: &FfmpegTools,
    cwd: &Path,
    file: &Path,
    cancel: &CancelToken,
) -> Result<TrackNumbers> {
    let name = file.display().to_string();
    let bad = |message: String| TranscodeError::Probe {
        file: name.clone(),
        message,
    };
    let info = probe_json(tools, cwd, &name, cancel)?;
    let entries = read_tracks(&cwd.join(file))?;
    let streams = info["streams"].as_array().cloned().unwrap_or_default();
    let mut numbers = TrackNumbers {
        video: 0,
        tagged: BTreeMap::new(),
        all: BTreeSet::new(),
    };
    let media = streams
        .iter()
        .filter(|s| s["codec_type"].as_str() != Some("attachment"));
    for (i, s) in media.enumerate() {
        let entry = entries
            .get(i)
            .ok_or_else(|| bad(format!("stream {i} has no track entry")))?;
        let kind = s["codec_type"].as_str().unwrap_or_default();
        let expected = match kind {
            "video" => 1,
            "audio" => 2,
            "subtitle" => 17,
            other => return Err(bad(format!("stream {i} has type {other}"))),
        };
        if entry.kind != expected {
            return Err(bad(format!(
                "stream {i} is {kind} but track entry {i} has type {}",
                entry.kind
            )));
        }
        let number =
            u32::try_from(entry.number).map_err(|_| bad("track number too large".into()))?;
        numbers.all.insert(number);
        if kind == "video" && numbers.video == 0 {
            numbers.video = number;
        }
        if let Some(tag) = s["tags"]["DVD_TRACK"].as_str() {
            numbers.tagged.insert(tag.to_owned(), number);
        }
    }
    if numbers.video == 0 {
        return Err(bad("no video track".into()));
    }
    Ok(numbers)
}
