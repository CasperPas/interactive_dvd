//! Which extracted segments a pack encodes, the output frame they are
//! fitted into, and the encodes themselves (resumable, `jobs` at a time).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use dvd_core::manifest::Manifest;
use dvd_parser::model::AspectRatio;
use dvd_parser::vob::DomainPlan;

use crate::encode_settings::{AudioSettings, VideoSettings};
use crate::error::{Result, TranscodeError};
use crate::extract::SegmentRecord;
use crate::ffmpeg_locator::FfmpegTools;
use crate::frame_geometry::{FrameGeometry, SourceFrame};
use crate::job_events::{CancelToken, EventSender, PackEvent};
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

/// Encodes `segments` (or takes them from an earlier run with the same
/// settings), `jobs` at a time; returns them in input order and the number
/// taken from the earlier run.
#[allow(clippy::too_many_arguments)]
pub fn encode_all(
    tools: &FfmpegTools,
    work: &Path,
    segments: &[&SegmentRecord],
    geometry: &FrameGeometry,
    video: &VideoSettings,
    audio: &AudioSettings,
    jobs: usize,
    events: &EventSender,
    cancel: &CancelToken,
) -> Result<(Vec<EncodedSegment>, usize)> {
    let filters: Vec<String> = segments
        .iter()
        .map(|r| geometry.filter(&r.domain, video.deinterlace))
        .collect();
    let fingerprints: Vec<String> = filters
        .iter()
        .zip(segments.iter().map(|r| r.domain.as_str()))
        .map(|(f, d)| {
            serde_json::json!({ "video": video, "audio": audio.for_domain(d), "filter": f })
                .to_string()
        })
        .collect();
    let results: Mutex<Vec<Option<Result<EncodedSegment>>>> =
        Mutex::new(segments.iter().map(|_| None).collect());
    let (next, failed, resumed) = (
        AtomicUsize::new(0),
        AtomicBool::new(false),
        AtomicUsize::new(0),
    );
    let worker = || {
        loop {
            let i = next.fetch_add(1, Ordering::SeqCst);
            if i >= segments.len() || failed.load(Ordering::SeqCst) {
                return;
            }
            let r = segments[i];
            let outcome = match load_finished(work, &r.name, &fingerprints[i]) {
                Some(done) => {
                    resumed.fetch_add(1, Ordering::SeqCst);
                    events.send(PackEvent::SegmentResumed {
                        segment: r.name.clone(),
                    });
                    Ok(done)
                }
                None => {
                    let started = Instant::now();
                    let plan = SegmentPlan {
                        record: r,
                        filter: &filters[i],
                        settings: &fingerprints[i],
                        video,
                        audio,
                    };
                    let done = encode_segment(tools, work, &plan, events, cancel);
                    if done.is_ok() {
                        events.send(PackEvent::SegmentFinished {
                            segment: r.name.clone(),
                            elapsed_seconds: started.elapsed().as_secs_f64(),
                        });
                    }
                    done
                }
            };
            if outcome.is_err() {
                failed.store(true, Ordering::SeqCst);
            }
            if let Ok(mut all) = results.lock() {
                all[i] = Some(outcome);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, segments.len().max(1)) {
            scope.spawn(worker);
        }
    });
    cancel.check()?;
    let all = results
        .into_inner()
        .map_err(|_| TranscodeError::Settings("an encode worker panicked".into()))?;
    let mut done = Vec::with_capacity(all.len());
    for (i, r) in all.into_iter().enumerate() {
        match r {
            Some(r) => done.push(r?),
            None => {
                return Err(TranscodeError::Settings(format!(
                    "segment {} was not encoded",
                    segments[i].name
                )));
            }
        }
    }
    Ok((done, resumed.into_inner()))
}
