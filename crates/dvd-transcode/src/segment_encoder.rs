//! One segment -> one video file plus one file per audio stream, then the
//! measurement of what the encoder wrote.
//!
//! Files go to `enc/<segment>.video.mkv` and `enc/<segment>.<kind><n>.mka`
//! as `.part` files and are renamed once ffmpeg succeeds; the measurement
//! record `enc/<segment>.encode.json` is written last and marks the segment
//! done, so a rerun with the same settings skips it.

use std::path::Path;

use dvd_parser::vob::ElementaryStream;
use serde::{Deserialize, Serialize};

use crate::encode_settings::{AudioSettings, VideoSettings};
use crate::error::{Result, TranscodeError, io_err, part_path, read_json, write_json};
use crate::extract::SegmentRecord;
use crate::ffmpeg_command::{AudioOutput, SegmentEncode, segment_encode_args};
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_ffmpeg;
use crate::job_events::{CancelToken, EventSender, PackEvent};
use crate::segment_measure::{audio_streams, measure_segment};

/// Directory of the encoded pieces, relative to the work directory.
pub const ENC_DIR: &str = "enc";

/// What one encoded segment holds, measured with ffprobe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncodedSegment {
    pub name: String,
    pub domain: String,
    /// Fingerprint of the settings used; a different one re-encodes.
    pub settings: String,
    /// Video file relative to the work directory.
    pub video_file: String,
    /// First video presentation time and end of the last frame (source clock).
    pub video_start: f64,
    pub video_end: f64,
    /// Keyframe presentation times (source clock).
    pub keyframes: Vec<f64>,
    /// NAV PTM span of the segment's cells (source clock).
    pub nav_start: f64,
    pub nav_end: f64,
    /// Timeline unit key and NAV start time of each cell, in file order.
    pub cells: Vec<(String, f64)>,
    pub audio: Vec<EncodedAudio>,
}

/// One audio piece of a segment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncodedAudio {
    pub stream: ElementaryStream,
    /// File relative to the work directory.
    pub file: String,
    /// First presentation time and end of the last packet (source clock).
    pub start: f64,
    pub end: f64,
    /// Stream format as ffprobe reports it, for matching silence.
    pub codec: String,
    pub sample_rate: u32,
    pub channel_layout: String,
    pub sample_fmt: String,
}

/// The encode of one segment.
#[derive(Debug, Clone, Copy)]
pub struct SegmentPlan<'a> {
    pub record: &'a SegmentRecord,
    pub filter: &'a str,
    /// Frames a second of the source (keyframe distance in seconds).
    pub frames_per_second: f64,
    pub settings: &'a str,
    pub video: &'a VideoSettings,
    pub audio: &'a AudioSettings,
}

/// The finished record of `name` when it was encoded with `settings` and
/// its files are still there.
pub fn load_finished(work: &Path, name: &str, settings: &str) -> Option<EncodedSegment> {
    let path = work.join(ENC_DIR).join(format!("{name}.encode.json"));
    let done: EncodedSegment = read_json(&path).ok()?;
    let files_exist = std::iter::once(&done.video_file)
        .chain(done.audio.iter().map(|a| &a.file))
        .all(|f| work.join(f).is_file());
    (done.settings == settings && files_exist).then_some(done)
}

/// NAV PTM span of a segment's cells (source clock, seconds): the first
/// cell's start to the last cell's end.
pub fn nav_span(r: &SegmentRecord) -> (f64, f64) {
    let start = r
        .cells
        .first()
        .map_or(0.0, |c| f64::from(c.first_pts.unwrap_or(0)) / 90_000.0);
    let end = r
        .cells
        .last()
        .and_then(|c| c.last_pts)
        .map_or(start, |p| f64::from(p) / 90_000.0);
    (start, end)
}

/// Encodes and measures one segment.
pub fn encode_segment(
    tools: &FfmpegTools,
    work: &Path,
    plan: &SegmentPlan<'_>,
    events: &EventSender,
    cancel: &CancelToken,
) -> Result<EncodedSegment> {
    let r = plan.record;
    let enc = work.join(ENC_DIR);
    std::fs::create_dir_all(&enc).map_err(io_err(&enc))?;
    let video_file = format!("{ENC_DIR}/{}.video.mkv", r.name);
    let streams = audio_streams(r);
    let audio: Vec<AudioOutput> = streams
        .iter()
        .map(|(stream, id, label)| AudioOutput {
            stream_id: *id,
            codec: plan.audio.codec_for(&r.domain, *stream),
            bitrate_kbps: plan.audio.bitrate_kbps,
            file: format!("{ENC_DIR}/{}.{label}.mka", r.name),
        })
        .collect();
    let cells: Vec<(String, f64)> = r
        .cells
        .iter()
        .map(|c| {
            (
                c.cell_ref.clone(),
                f64::from(c.first_pts.unwrap_or(0)) / 90_000.0,
            )
        })
        .collect();
    let keyframes: Vec<f64> = cells.iter().map(|c| c.1).collect();
    let (nav_start, nav_end) = nav_span(r);
    let part = |f: &str| part_path(Path::new(f)).to_string_lossy().into_owned();
    let mut part_audio = audio.clone();
    part_audio.iter_mut().for_each(|a| a.file = part(&a.file));
    let input = format!("segments/{}", r.file);
    let args = segment_encode_args(&SegmentEncode {
        input: &input,
        video_file: &part(&video_file),
        frames_per_second: plan.frames_per_second,
        filter: plan.filter,
        keyframes: &keyframes,
        video: plan.video,
        audio: &part_audio,
    });
    let total = (nav_end - nav_start).max(0.0);
    events.send(PackEvent::SegmentStarted {
        segment: r.name.clone(),
        seconds: total,
    });
    run_ffmpeg(&tools.ffmpeg, &args, work, cancel, &mut |p| {
        events.send(PackEvent::Encode {
            segment: r.name.clone(),
            done_seconds: p
                .out_time
                .map_or(0.0, |t| (t - nav_start).clamp(0.0, total)),
            total_seconds: total,
            fps: p.fps,
            speed: p.speed,
        });
    })?;
    for f in std::iter::once(&video_file).chain(audio.iter().map(|a| &a.file)) {
        let (from, to) = (work.join(part(f)), work.join(f));
        std::fs::rename(&from, &to).map_err(io_err(&to))?;
    }
    let mut done = EncodedSegment {
        name: r.name.clone(),
        domain: r.domain.clone(),
        settings: plan.settings.to_owned(),
        video_file,
        video_start: 0.0,
        video_end: 0.0,
        keyframes: Vec::new(),
        nav_start,
        nav_end,
        cells,
        audio: Vec::new(),
    };
    let files: Vec<(ElementaryStream, String)> = streams
        .iter()
        .zip(&audio)
        .map(|(s, a)| (s.0, a.file.clone()))
        .collect();
    measure_segment(tools, work, &mut done, &files, cancel)?;
    if let Some((key, t)) = done
        .cells
        .iter()
        .find(|(_, t)| !done.keyframes.iter().any(|k| (k - t).abs() <= 0.0015))
    {
        return Err(TranscodeError::Timeline(format!(
            "{}: no keyframe at the start of {key} ({t:.4} s); the encoder ignored the forced keyframe",
            r.name
        )));
    }
    write_json(
        &work.join(ENC_DIR).join(format!("{}.encode.json", r.name)),
        &done,
    )?;
    Ok(done)
}
