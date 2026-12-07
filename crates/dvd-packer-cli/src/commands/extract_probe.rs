//! Optional ffprobe sanity check of the extracted segments: the streams
//! ffprobe finds and its duration against the NAV PTM span of the cells
//! (the IFO cell times are printed beside it; they are approximate).
//! Uses the ffprobe the tools lookup found; a cancelled run stops it.

use std::path::Path;

use dvd_transcode::extract::SegmentRecord;
use dvd_transcode::ffmpeg_process::run_capture;
use dvd_transcode::{CancelToken, FfmpegTools, TranscodeError};

/// Allowed difference between the ffprobe duration and the NAV PTM span.
const TOLERANCE_SECONDS: f64 = 0.1;
const TOLERANCE_RATIO: f64 = 0.01;

/// Probes every non-empty segment and prints one line each, flagging
/// segments without video or whose duration is off; returns the number of
/// flagged segments. A segment whose ffprobe fails is flagged with the reason.
pub fn probe_segments(
    tools: &FfmpegTools,
    dir: &Path,
    records: &[SegmentRecord],
    cancel: &CancelToken,
) -> anyhow::Result<usize> {
    let mut outliers = 0;
    for r in records.iter().filter(|r| r.sectors_written > 0) {
        let args: Vec<String> = [
            "-v",
            "error",
            "-probesize",
            "200M",
            "-analyzeduration",
            "200M",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name",
            "-of",
            "json",
        ]
        .map(str::to_owned)
        .into_iter()
        .chain(std::iter::once(r.file.clone()))
        .collect();
        let out = match run_capture(&tools.ffprobe, &args, dir, cancel) {
            Ok(out) => out,
            Err(TranscodeError::Cancelled) => anyhow::bail!("cancelled"),
            Err(e) => {
                outliers += 1;
                println!("probe {}: {e}  OUTLIER", r.file);
                continue;
            }
        };
        let json: serde_json::Value = serde_json::from_slice(&out).unwrap_or_default();
        let duration = json["format"]["duration"]
            .as_str()
            .and_then(|d| d.parse::<f64>().ok());
        let streams: Vec<String> = json["streams"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| {
                        let field = |k: &str| s[k].as_str().unwrap_or("?").to_owned();
                        format!("{}:{}", field("codec_type"), field("codec_name"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let ifo: f64 = r.cells.iter().filter_map(|c| c.ifo_duration).sum();
        let ptm: f64 = r
            .cells
            .iter()
            .filter_map(|c| Some(f64::from(c.last_pts?.checked_sub(c.first_pts?)?) / 90_000.0))
            .sum();
        let off =
            duration.is_none_or(|d| (d - ptm).abs() > TOLERANCE_SECONDS.max(ptm * TOLERANCE_RATIO));
        let no_video = !streams.iter().any(|s| s.starts_with("video"));
        let flag = if off || no_video {
            outliers += 1;
            "  OUTLIER"
        } else {
            ""
        };
        println!(
            "probe {}: ffprobe {:.3} s, IFO {ifo:.3} s, NAV PTM {ptm:.3} s, streams [{}]{flag}",
            r.file,
            duration.unwrap_or(f64::NAN),
            streams.join(", ")
        );
    }
    Ok(outliers)
}
