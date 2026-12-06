//! One audio track per (domain, physical stream): its pieces placed at
//! their segments' timeline offsets, gaps and the tail filled with silence.
//!
//! The track is one ffconcat list. A piece is cut to its segment's video
//! window (`inpoint`/`outpoint` in the source clock), so its audio keeps
//! the offset it had to the video on the disc, and anything past the
//! segment end is dropped (audio is cut only at segment boundaries). The
//! list starts at the first piece's segment; the mux places it there with
//! `-itsoffset`. After the last piece, and between pieces that are not
//! adjacent, silence in the track's own format fills the time to the next
//! piece or the end of the timeline (VLC's clock stops where the selected
//! track's data ends). The gap before the first piece stays empty.

use dvd_parser::vob::ElementaryStream;

use crate::segment_encoder::{EncodedAudio, EncodedSegment};
use crate::timeline_builder::{Placement, duration_ms};

/// One planned audio track.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrackPlan {
    pub domain: String,
    pub stream: ElementaryStream,
    /// File stem inside `mux/` (`a-vts1t-ac3-0`).
    pub stem: String,
    /// Timeline start of the first piece (seconds).
    pub start: f64,
    /// ffconcat list (paths relative to `mux/`).
    pub list: String,
    /// Longest silence the list uses; 0 when none is needed.
    pub silence_seconds: f64,
    /// Silence placed after the last piece (trailing padding).
    pub trailing_silence: f64,
    /// Format of the first piece, for the silence.
    pub format: EncodedAudio,
    /// Per piece: timeline offset of its segment and the audio start
    /// relative to the segment's first video frame on the disc.
    pub joins: Vec<(f64, f64)>,
}

/// Plans every audio track of `segments` (in timeline order) placed by
/// `placement`; tracks come out in the order their first piece appears.
pub fn plan_audio_tracks(
    segments: &[EncodedSegment],
    placement: &Placement,
) -> Vec<AudioTrackPlan> {
    let mut keys: Vec<(String, ElementaryStream)> = Vec::new();
    for s in segments {
        for a in &s.audio {
            let key = (s.domain.clone(), a.stream);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys.into_iter()
        .map(|(domain, stream)| plan_track(segments, placement, domain, stream))
        .collect()
}

fn plan_track(
    segments: &[EncodedSegment],
    placement: &Placement,
    domain: String,
    stream: ElementaryStream,
) -> AudioTrackPlan {
    let pieces: Vec<(usize, &EncodedAudio)> = segments
        .iter()
        .enumerate()
        .filter(|(_, s)| s.domain == domain)
        .filter_map(|(i, s)| s.audio.iter().find(|a| a.stream == stream).map(|a| (i, a)))
        .collect();
    let label = pieces[0]
        .1
        .file
        .rsplit('.')
        .nth(1)
        .unwrap_or("audio")
        .to_owned();
    let stem = format!("a-{domain}-{label}");
    let silence_file = format!("{stem}.silence.mka");
    let mut list = String::from("ffconcat version 1.0\n");
    let mut silence_seconds: f64 = 0.0;
    let mut trailing_silence = 0.0;
    let mut joins = Vec::new();
    let mut silence = |list: &mut String, from_ms: i64, to_ms: i64| {
        let len = (to_ms - from_ms) as f64 / 1000.0;
        list.push_str(&format!(
            "file '{silence_file}'\ninpoint 0\noutpoint {len:.3}\nduration {len:.3}\n"
        ));
        silence_seconds = silence_seconds.max(len);
        len
    };
    for (n, &(i, a)) in pieces.iter().enumerate() {
        let s = &segments[i];
        let d = duration_ms(s);
        let (inpoint, outpoint) = (s.video_start, s.video_start + d as f64 / 1000.0);
        list.push_str(&format!(
            "file '../{}'\ninpoint {inpoint:.6}\noutpoint {outpoint:.6}\nduration {:.3}\n",
            a.file,
            d as f64 / 1000.0
        ));
        joins.push((placement.offset(i), a.start - s.video_start));
        let piece_end = placement.offsets_ms[i] + d;
        let next_start = pieces
            .get(n + 1)
            .map_or(placement.end_ms, |&(j, _)| placement.offsets_ms[j]);
        if next_start > piece_end {
            let len = silence(&mut list, piece_end, next_start);
            if n + 1 == pieces.len() {
                trailing_silence = len;
            }
        }
    }
    AudioTrackPlan {
        start: placement.offset(pieces[0].0),
        domain,
        stream,
        stem,
        list,
        silence_seconds,
        trailing_silence,
        format: pieces[0].1.clone(),
        joins,
    }
}
