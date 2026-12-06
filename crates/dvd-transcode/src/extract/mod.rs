//! Extraction: walk the VOBs of a DVD-Video source into a work directory
//! (pipeline steps 3 and 4: VOB walker and subpicture renderer).
//!
//! Work directory layout:
//! - `segments/<domain>-v<vob>-c<first>..<last>.vob`: program stream per
//!   segment, plus `<same>.json` and `<same>.sp<n>.idx/.sub` per title
//!   subpicture stream;
//! - `overlays/`: content-named PNGs (staging for the zip);
//! - `button-sets.json`, `overlays.zip`, `sector-map.json`.
//!
//! Segments already complete in the work directory are skipped, so an
//! interrupted run resumes where it stopped.

mod disc_outputs;
mod overlay_images;
mod segment_files;
mod segment_records;
mod segment_vobsub;
mod work_dir_sink;

use std::path::Path;

use dvd_parser::Disc;
use dvd_parser::source::DvdSource;
use dvd_parser::vob::{DomainPlan, disc_domains, plan_domain_with_probe, walk_domain};
use dvd_spu::OverlayStore;

pub use disc_outputs::ExtractReport;
pub use segment_records::{
    ButtonSetRecord, CellRecord, SectorMap, SectorMapEntry, SegmentRecord, VobSubRecord,
};

use crate::error::{Result, TranscodeError, io_err};
use crate::job_events::{CancelToken, EventSender};
use work_dir_sink::WorkDirSink;

/// What extraction produced: the per-domain plans and the checked records.
#[derive(Debug)]
pub struct Extraction {
    pub plans: Vec<DomainPlan>,
    pub report: ExtractReport,
}

/// Fills `work` from `source` (resuming finished segments) and runs the
/// consistency checks; fails when a check does not hold.
pub fn extract_work_dir(
    source: &dyn DvdSource,
    disc: &Disc,
    work: &Path,
    events: &EventSender,
    cancel: &CancelToken,
) -> Result<Extraction> {
    let segments_dir = work.join("segments");
    std::fs::create_dir_all(&segments_dir).map_err(io_err(&segments_dir))?;
    let overlays = work.join("overlays");
    let store = OverlayStore::open(&overlays).map_err(io_err(&overlays))?;

    let mut plans = Vec::new();
    for input in disc_domains(disc) {
        let plan = plan_domain_with_probe(source, input)?;
        events.info(format!(
            "plan {}: {} cells in {} segments ({} routed)",
            plan.input.domain,
            plan.segments.iter().map(|s| s.cells.len()).sum::<usize>(),
            plan.segments.len(),
            plan.segments.iter().filter(|s| s.routed).count()
        ));
        plan.warnings
            .iter()
            .for_each(|w| events.warning(format!("{}: {w}", plan.input.domain)));
        plans.push(plan);
    }
    for plan in &plans {
        let mut sink = WorkDirSink::new(&segments_dir, plan, &store, events, cancel);
        let walked = walk_domain(source, plan, &mut sink);
        cancel.check()?;
        walked?;
    }
    let report = disc_outputs::write_outputs(work, &plans, &store)?;
    report.lines.iter().for_each(|l| events.info(l.clone()));
    for r in &report.records {
        r.warnings
            .iter()
            .for_each(|w| events.warning(format!("{}: {w}", r.name)));
    }
    if !report.problems.is_empty() {
        return Err(TranscodeError::Extraction(report.problems.clone()));
    }
    Ok(Extraction { plans, report })
}
