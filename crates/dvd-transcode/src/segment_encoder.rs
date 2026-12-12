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
    /// Timeline unit key and anchor time of each cell, in file order: the
    /// cell's NAV start, except a segment's first cell whose NAV start has
    /// no video frame (see [`anchor_cells`]).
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
    match anchor_cells(&mut done.cells, done.video_start, &done.keyframes) {
        Ok(Some((key, t))) => events.warning(format!(
            "{}: no frame at the start of {key} ({t:.4} s); the cell starts at the \
             segment's first frame ({:.4} s)",
            r.name, done.video_start
        )),
        Ok(None) => {}
        Err((key, t)) => {
            return Err(TranscodeError::Timeline(format!(
                "{}: no keyframe at the start of {key} ({t:.4} s); the encoder ignored the forced keyframe",
                r.name
            )));
        }
    }
    write_json(
        &work.join(ENC_DIR).join(format!("{}.encode.json", r.name)),
        &done,
    )?;
    Ok(done)
}

/// Largest distance between a cell's expected start and the keyframe that
/// marks it (timestamps are rounded to 1 ms on both sides).
const KEYFRAME_TOLERANCE: f64 = 0.0015;

/// How far a segment's first cell NAV start may sit from the segment's
/// first video frame while still anchoring the cell there. A disc can
/// start off the frame grid: the first VOBU's presentation window (the
/// NAV start, where its audio begins) precedes its first GOP's I-frame
/// by a few frames, with leading B frames presented before the window
/// and no frame at all inside it; or the first frame can trail the
/// window by the mux delay. The segment file begins at that cell's
/// first sector, so its first frame belongs to the cell either way.
const FIRST_CELL_ANCHOR_LEEWAY: f64 = 1.0;

/// Checks that every cell start has its forced keyframe and rewrites the
/// first cell's anchor to the segment's first frame when the disc starts
/// off the frame grid (no frame — hence no keyframe — at its NAV start).
/// Returns the `(key, NAV start)` anchored that way, or the first
/// `(key, NAV start)` with no keyframe, which the encoder missed.
///
/// Only the first cell has this fallback: it is the one cell of the
/// segment whose start is the segment's own first frame, always a
/// keyframe. Every later cell must keep its keyframe exactly at its NAV
/// start, so an encoder that ignores forced keyframes still fails there.
fn anchor_cells(
    cells: &mut [(String, f64)],
    video_start: f64,
    keyframes: &[f64],
) -> std::result::Result<Option<(String, f64)>, (String, f64)> {
    let has_keyframe = |t: f64| {
        keyframes
            .iter()
            .any(|k| (k - t).abs() <= KEYFRAME_TOLERANCE)
    };
    let mut anchored = None;
    for (i, (key, t)) in cells.iter_mut().enumerate() {
        if has_keyframe(*t) {
            continue;
        }
        if i == 0
            && (*t - video_start).abs() <= FIRST_CELL_ANCHOR_LEEWAY
            && has_keyframe(video_start)
        {
            anchored = Some((key.clone(), *t));
            *t = video_start;
            continue;
        }
        return Err((key.clone(), *t));
    }
    Ok(anchored)
}

#[cfg(test)]
mod tests {
    use super::anchor_cells;

    fn cells(list: &[(&str, f64)]) -> Vec<(String, f64)> {
        list.iter().map(|(k, t)| ((*k).to_owned(), *t)).collect()
    }

    #[test]
    fn exact_keyframes_pass_unchanged() {
        let mut c = cells(&[("s/c1", 0.3003), ("s/c2", 32.032)]);
        let got = anchor_cells(&mut c, 0.3003, &[0.3003, 32.032]);
        assert_eq!(got, Ok(None));
        assert_eq!(c, cells(&[("s/c1", 0.3003), ("s/c2", 32.032)]));
    }

    #[test]
    fn first_cell_off_the_frame_grid_anchors_at_the_first_frame() {
        // Oxford Elementary title 1: NAV/audio at 0.3003 s, presented
        // frames at 0.2336, 0.2669, then 0.3670 (no frame at 0.3003);
        // the encoder keyframes the first frame after the window.
        let mut c = cells(&[("s/c1", 0.3003), ("s/c2", 32.032)]);
        let got = anchor_cells(&mut c, 0.234, &[0.234, 0.367, 32.032]);
        assert_eq!(got, Ok(Some(("s/c1".to_owned(), 0.3003))));
        assert_eq!(c[0].1, 0.234);
        assert_eq!(c[1].1, 32.032);
    }

    #[test]
    fn first_cell_before_the_first_frame_anchors_at_the_first_frame() {
        let mut c = cells(&[("s/c1", 0.54)]);
        let got = anchor_cells(&mut c, 0.56, &[0.56]);
        assert_eq!(got, Ok(Some(("s/c1".to_owned(), 0.54))));
        assert_eq!(c[0].1, 0.56);
    }

    #[test]
    fn a_later_cell_without_its_keyframe_still_fails() {
        let mut c = cells(&[("s/c1", 0.3003), ("s/c2", 32.032)]);
        let got = anchor_cells(&mut c, 0.234, &[0.234, 0.367]);
        assert_eq!(got, Err(("s/c2".to_owned(), 32.032)));
    }

    #[test]
    fn first_cell_far_from_the_first_frame_fails() {
        let mut c = cells(&[("s/c1", 5.0)]);
        let got = anchor_cells(&mut c, 0.234, &[0.234]);
        assert_eq!(got, Err(("s/c1".to_owned(), 5.0)));
    }

    #[test]
    fn first_cell_without_a_keyframe_at_the_first_frame_fails() {
        let mut c = cells(&[("s/c1", 0.3003)]);
        let got = anchor_cells(&mut c, 0.234, &[0.367]);
        assert_eq!(got, Err(("s/c1".to_owned(), 0.3003)));
    }
}
