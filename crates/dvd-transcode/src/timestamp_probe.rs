//! Measured timestamps: ffprobe packet listings of encoded files and of the
//! joined video, reduced to keyframe times and stream extents.

use std::path::Path;

use crate::error::{Result, TranscodeError};
use crate::ffmpeg_command::strings;
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_capture;
use crate::job_events::CancelToken;

/// One packet as ffprobe reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacketTime {
    /// Presentation time, seconds.
    pub pts: f64,
    /// Packet duration, seconds (0 when unknown).
    pub duration: f64,
    pub key: bool,
}

/// First presentation time and end (last presentation time plus its
/// duration) of a stream.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub start: f64,
    pub end: f64,
}

/// Lists the packets of stream `select` (`v:0`, `a:0`, ...) of `file`
/// (relative to `cwd`). A cancelled pack stops the ffprobe run.
pub fn probe_packets(
    tools: &FfmpegTools,
    cwd: &Path,
    file: &str,
    select: &str,
    cancel: &CancelToken,
) -> Result<Vec<PacketTime>> {
    let args = strings(&[
        "-v",
        "error",
        "-select_streams",
        select,
        "-show_entries",
        "packet=pts_time,duration_time,flags",
        "-of",
        "compact=p=0",
        file,
    ]);
    let out = run_capture(&tools.ffprobe, &args, cwd, cancel)?;
    Ok(parse_packets(&String::from_utf8_lossy(&out)))
}

/// Parses `pts_time=..|duration_time=..|flags=K__` lines; packets without a
/// presentation time are skipped.
pub fn parse_packets(text: &str) -> Vec<PacketTime> {
    text.lines()
        .filter_map(|line| {
            let mut p = PacketTime {
                pts: f64::NAN,
                duration: 0.0,
                key: false,
            };
            for field in line.split('|') {
                match field.split_once('=') {
                    Some(("pts_time", v)) => p.pts = v.parse().unwrap_or(f64::NAN),
                    Some(("duration_time", v)) => p.duration = v.parse().unwrap_or(0.0),
                    Some(("flags", v)) => p.key = v.starts_with('K'),
                    _ => {}
                }
            }
            p.pts.is_finite().then_some(p)
        })
        .collect()
}

/// Presentation times of the keyframes, sorted.
pub fn keyframes(packets: &[PacketTime]) -> Vec<f64> {
    let mut k: Vec<f64> = packets.iter().filter(|p| p.key).map(|p| p.pts).collect();
    k.sort_by(f64::total_cmp);
    k
}

/// Extent of the packets; `None` when there are none.
pub fn extent(packets: &[PacketTime]) -> Option<Extent> {
    let start = packets.iter().map(|p| p.pts).min_by(f64::total_cmp)?;
    let end = packets
        .iter()
        .map(|p| p.pts + p.duration)
        .max_by(f64::total_cmp)?;
    Some(Extent { start, end })
}

/// `ffprobe -show_streams -show_format -show_chapters` as JSON.
pub fn probe_json(
    tools: &FfmpegTools,
    cwd: &Path,
    file: &str,
    cancel: &CancelToken,
) -> Result<serde_json::Value> {
    let args = strings(&[
        "-v",
        "error",
        "-show_streams",
        "-show_format",
        "-show_chapters",
        "-of",
        "json",
        file,
    ]);
    let out = run_capture(&tools.ffprobe, &args, cwd, cancel)?;
    serde_json::from_slice(&out).map_err(|e| TranscodeError::Probe {
        file: file.to_owned(),
        message: e.to_string(),
    })
}

/// Rounds seconds to whole milliseconds (Matroska's timestamp unit as
/// ffmpeg writes it).
pub fn round_ms(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}
