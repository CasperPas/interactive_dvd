//! The output timeline: encoded segments placed end to end in disc order,
//! and every cell's range measured on the joined video.
//!
//! A segment lasts as long as its video or its NAV PTM span, whichever is
//! longer (a still menu holds one frame but its VOBU, and its audio, last
//! longer), rounded to Matroska's millisecond. Offsets are sums of those
//! durations in whole milliseconds. A cell starts at the keyframe the
//! encoder placed at its first frame, read back from the joined video; it
//! ends where the next cell of its segment starts, or at the segment end.
//! A segment's first cell may be anchored at the segment's first frame
//! instead of its NAV start when the disc starts off the frame grid (see
//! `segment_encoder::anchor_cells`); its anchor and its first frame then
//! coincide, so it starts at the segment's offset.

use std::collections::BTreeMap;

use dvd_core::manifest::TimelineRange;

use crate::segment_encoder::EncodedSegment;
use crate::timestamp_probe::round_ms;

/// Largest distance between a cell's expected start and the keyframe that
/// marks it (timestamps are rounded to 1 ms on both sides).
const KEYFRAME_TOLERANCE: f64 = 0.0015;

/// Segment durations in whole milliseconds.
pub fn duration_ms(s: &EncodedSegment) -> i64 {
    let video = s.video_end - s.video_start;
    let nav = s.nav_end - s.nav_start;
    (video.max(nav) * 1000.0).round() as i64
}

/// Start of every segment on the output timeline and the timeline end, in
/// milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub offsets_ms: Vec<i64>,
    pub end_ms: i64,
}

impl Placement {
    pub fn plan(segments: &[EncodedSegment]) -> Self {
        let mut offsets_ms = Vec::with_capacity(segments.len());
        let mut at = 0;
        for s in segments {
            offsets_ms.push(at);
            at += duration_ms(s);
        }
        Self {
            offsets_ms,
            end_ms: at,
        }
    }

    pub fn offset(&self, i: usize) -> f64 {
        self.offsets_ms[i] as f64 / 1000.0
    }

    pub fn end(&self) -> f64 {
        self.end_ms as f64 / 1000.0
    }
}

/// ffconcat list joining the segment videos (paths relative to the list,
/// which lives one directory below the work directory). `inpoint` names
/// each piece's first timestamp so the piece is placed by it: Matroska
/// files of a single frame report no start time, and the demuxer would
/// otherwise place them by timestamp 0.
pub fn video_concat_list(segments: &[EncodedSegment]) -> String {
    let mut list = String::from("ffconcat version 1.0\n");
    for s in segments {
        list.push_str(&format!(
            "file '../{}'\ninpoint {:.3}\nduration {:.3}\n",
            s.video_file,
            s.video_start,
            duration_ms(s) as f64 / 1000.0
        ));
    }
    list
}

/// Measures every cell on the joined video, whose keyframe times are
/// `keyframes` (sorted). Fails when a cell start has no keyframe.
pub fn measure_cells(
    segments: &[EncodedSegment],
    placement: &Placement,
    keyframes: &[f64],
) -> Result<BTreeMap<String, TimelineRange>, String> {
    let mut timeline = BTreeMap::new();
    for (i, s) in segments.iter().enumerate() {
        let offset = placement.offset(i);
        let seg_end = (placement.offsets_ms[i] + duration_ms(s)) as f64 / 1000.0;
        let mut starts = Vec::with_capacity(s.cells.len());
        for (key, nav_start) in &s.cells {
            let expected = offset + (nav_start - s.video_start).max(0.0);
            let found = nearest(keyframes, expected)
                .filter(|k| (k - expected).abs() <= KEYFRAME_TOLERANCE)
                .ok_or_else(|| {
                    format!("{key}: no keyframe near {expected:.3} s in the joined video")
                })?;
            // Millisecond values (the Matroska timestamp unit), so the
            // manifest's numbers survive a JSON round trip unchanged.
            starts.push((key, round_ms(found)));
        }
        for (n, (key, start)) in starts.iter().enumerate() {
            let end = starts.get(n + 1).map_or(seg_end, |next| next.1);
            if end <= *start {
                return Err(format!(
                    "{key}: measured range {start:.3}..{end:.3} is empty"
                ));
            }
            timeline.insert((*key).clone(), TimelineRange { start: *start, end });
        }
    }
    Ok(timeline)
}

/// The value of sorted `values` closest to `t`.
fn nearest(values: &[f64], t: f64) -> Option<f64> {
    let i = values.partition_point(|&v| v < t);
    let before = i.checked_sub(1).map(|j| values[j]);
    let after = values.get(i).copied();
    match (before, after) {
        (Some(a), Some(b)) => Some(if t - a <= b - t { a } else { b }),
        (a, b) => a.or(b),
    }
}
