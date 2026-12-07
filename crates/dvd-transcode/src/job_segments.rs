//! Which extracted segments a pack encodes, the output frame they are
//! fitted into, and the encodes themselves (resumable, `jobs` at a time).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use dvd_core::manifest::Manifest;
use dvd_parser::model::AspectRatio;
use dvd_parser::vob::DomainPlan;

use dvd_parser::model::TvStandard;

use crate::encode_settings::{AudioSettings, VideoSettings};
use crate::error::Result;
use crate::extract::SegmentRecord;
use crate::ffmpeg_command::DEFAULT_FRAME_RATE;
use crate::ffmpeg_locator::FfmpegTools;
use crate::frame_geometry::{FrameGeometry, SourceFrame};
use crate::job_events::{CancelToken, EventSender, PackEvent};
use crate::parallel_work::run_indexed;
use crate::segment_encoder::{EncodedSegment, SegmentPlan, encode_segment, load_finished};

/// Segments to encode, in disc order: those with data, unless every cell
/// a PGC played belongs to PGCs removed by the structure options (cells no
/// PGC ever played are kept, as extraction keeps them).
pub fn select_segments<'a>(records: &'a [SegmentRecord], nav: &Manifest) -> Vec<&'a SegmentRecord> {
    let played: BTreeSet<&str> = nav
        .pgcs
        .values()
        .flat_map(|p| p.cells.iter().map(|c| c.cell_ref.as_str()))
        .collect();
    records
        .iter()
        .filter(|r| r.sectors_written > 0)
        .filter(|r| {
            r.cells.iter().any(|c| played.contains(c.cell_ref.as_str()))
                || r.cells.iter().all(|c| !c.referenced)
        })
        .collect()
}

/// Output geometry for the domains of `segments`.
pub fn plan_geometry(
    plans: &[DomainPlan],
    segments: &[&SegmentRecord],
    upscale: bool,
) -> FrameGeometry {
    let used: BTreeSet<&str> = segments.iter().map(|r| r.domain.as_str()).collect();
    let domains: BTreeMap<String, SourceFrame> = plans
        .iter()
        .filter(|p| used.contains(p.input.domain.as_str()))
        .map(|p| {
            let v = &p.input.video;
            let frame = SourceFrame {
                width: u32::from(v.width),
                height: u32::from(v.height),
                wide: v.aspect_ratio == AspectRatio::SixteenByNine,
            };
            (p.input.domain.clone(), frame)
        })
        .collect();
    FrameGeometry::plan(&domains, upscale)
}

/// Frames a second of each domain of `plans`: 25 for PAL, 30000/1001 for
/// NTSC (the keyframe distance in seconds is turned into frames with it).
pub fn plan_frame_rates(plans: &[DomainPlan]) -> BTreeMap<String, f64> {
    plans
        .iter()
        .map(|p| {
            let fps = match p.input.video.standard {
                TvStandard::Ntsc => 30_000.0 / 1_001.0,
                TvStandard::Pal | TvStandard::Reserved(_) => DEFAULT_FRAME_RATE,
            };
            (p.input.domain.clone(), fps)
        })
        .collect()
}

/// How the segments of one pack are encoded.
#[derive(Debug, Clone, Copy)]
pub struct EncodeChoices<'a> {
    pub geometry: &'a FrameGeometry,
    /// Frames a second of each domain (keyframe distances in seconds are frames).
    pub frames_per_second: &'a BTreeMap<String, f64>,
    pub video: &'a VideoSettings,
    pub audio: &'a AudioSettings,
    /// [`SourceFingerprint::key`](crate::source_fingerprint::SourceFingerprint::key)
    /// of the disc.
    pub source: &'a str,
    /// Segments encoded at the same time.
    pub jobs: usize,
}

/// Settings fingerprint of one segment's encode: everything that shapes
/// the encoded files, including the disc and the sectors the segment was
/// cut from, so an encode is reused only for the very same input.
fn encode_fingerprint(c: &EncodeChoices<'_>, r: &SegmentRecord, filter: &str) -> String {
    let sectors: Vec<&Vec<[u32; 2]>> = r.cells.iter().map(|cell| &cell.ranges).collect();
    serde_json::json!({
        "video": c.video,
        "audio": c.audio.for_domain(&r.domain),
        "filter": filter,
        "source": c.source,
        "sectors": sectors,
    })
    .to_string()
}

/// Encodes `segments` (or takes them from an earlier run with the same
/// settings), `jobs` at a time; returns them in input order and the number
/// taken from the earlier run. The first failed encode stops the others.
pub fn encode_all(
    tools: &FfmpegTools,
    work: &Path,
    segments: &[&SegmentRecord],
    choices: &EncodeChoices<'_>,
    events: &EventSender,
    cancel: &CancelToken,
) -> Result<(Vec<EncodedSegment>, usize)> {
    let (video, audio) = (choices.video, choices.audio);
    let filters: Vec<String> = segments
        .iter()
        .map(|r| choices.geometry.filter(&r.domain, video.deinterlace))
        .collect();
    let fingerprints: Vec<String> = segments
        .iter()
        .zip(&filters)
        .map(|(r, f)| encode_fingerprint(choices, r, f))
        .collect();
    let resumed = AtomicUsize::new(0);
    let done = run_indexed(segments.len(), choices.jobs, cancel, |i, token| {
        let r = segments[i];
        if let Some(done) = load_finished(work, &r.name, &fingerprints[i]) {
            resumed.fetch_add(1, Ordering::SeqCst);
            events.send(PackEvent::SegmentResumed {
                segment: r.name.clone(),
            });
            return Ok(done);
        }
        let started = Instant::now();
        let plan = SegmentPlan {
            record: r,
            filter: &filters[i],
            frames_per_second: choices
                .frames_per_second
                .get(&r.domain)
                .copied()
                .unwrap_or(DEFAULT_FRAME_RATE),
            settings: &fingerprints[i],
            video,
            audio,
        };
        let done = encode_segment(tools, work, &plan, events, token)?;
        events.send(PackEvent::SegmentFinished {
            segment: r.name.clone(),
            elapsed_seconds: started.elapsed().as_secs_f64(),
        });
        Ok(done)
    })?;
    Ok((done, resumed.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode_settings::{Deinterlace, VideoCodec};

    fn record(ranges: serde_json::Value) -> SegmentRecord {
        serde_json::from_value(serde_json::json!({
            "name": "vts1t-v1-c1..1", "domain": "vts1t", "file": "x.vob", "routed": false,
            "cells": [{
                "ref": "vts1t/v1c1", "vob": 1, "cell": 1, "first_pts": 0, "last_pts": 90000,
                "sectors": 10, "ranges": ranges, "nav_packs": 1, "nav_id_mismatches": 0,
                "referenced": true, "angle": false, "ifo_duration": 1.0
            }],
            "streams": [], "sectors_written": 10, "sectors_skipped": 0, "origin_ptm": null,
            "subpictures": [], "button_sets": [], "warnings": []
        }))
        .expect("segment record shape")
    }

    #[test]
    fn encode_fingerprint_changes_with_the_disc_and_the_sectors() {
        let video = VideoSettings {
            codec: VideoCodec::SvtAv1,
            quality: 24,
            preset: "8".into(),
            ten_bit: true,
            deinterlace: Deinterlace::Bwdif,
            upscale: false,
            advanced: Default::default(),
        };
        let geometry = FrameGeometry::plan(&BTreeMap::new(), false);
        let audio = AudioSettings::default();
        let rates = BTreeMap::new();
        let choices = |source| EncodeChoices {
            geometry: &geometry,
            frames_per_second: &rates,
            video: &video,
            audio: &audio,
            source,
            jobs: 1,
        };
        let r = record(serde_json::json!([[0, 9]]));
        let base = encode_fingerprint(&choices("disc-a"), &r, "f");
        assert_eq!(base, encode_fingerprint(&choices("disc-a"), &r, "f"));
        assert_ne!(base, encode_fingerprint(&choices("disc-b"), &r, "f"));
        let moved = record(serde_json::json!([[100, 109]]));
        assert_ne!(base, encode_fingerprint(&choices("disc-a"), &moved, "f"));
    }

    #[test]
    fn default_encode_fingerprint_is_pinned() {
        // The archival-av1 preset with default audio: an unfinished pack
        // made with these settings must keep resuming.
        let video = VideoSettings {
            codec: VideoCodec::SvtAv1,
            quality: 24,
            preset: "6".into(),
            ten_bit: true,
            deinterlace: Deinterlace::Off,
            upscale: false,
            advanced: Default::default(),
        };
        let geometry = FrameGeometry::plan(&BTreeMap::new(), false);
        let audio = AudioSettings::default();
        let rates = BTreeMap::new();
        let choices = EncodeChoices {
            geometry: &geometry,
            frames_per_second: &rates,
            video: &video,
            audio: &audio,
            source: "disc-a",
            jobs: 1,
        };
        let r = record(serde_json::json!([[0, 9]]));
        assert_eq!(
            encode_fingerprint(&choices, &r, "f"),
            r#"{"audio":{"bitrate_kbps":192,"compressed":"copy","lpcm":"flac"},"filter":"f","sectors":[[[0,9]]],"source":"disc-a","video":{"codec":"svt-av1","deinterlace":"off","preset":"6","quality":24,"ten_bit":true,"upscale":false}}"#
        );
    }
}
