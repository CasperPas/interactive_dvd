//! Walks a domain's VOB set pack by pack and routes every pack to its
//! segment and cell.
//!
//! Direct spans route by the C_ADT: a sector belongs to the cell whose
//! range holds it; the NAV pack IDs are only a cross-check. Each cell range
//! must start with a NAV pack; sectors before the first one are skipped
//! with a warning. Routed (interleaved) spans route each VOBU by the VOB ID
//! and Cell ID in its NAV pack's DSI.
//!
//! Memory stays constant: sectors are read in fixed chunks and nothing but
//! per-cell counters, one open button set and partial SPUs is kept.

use super::extract_events::{ExtractSink, Progress};
use super::planned_cell::SectorRange;
use super::segment_plan::{DomainPlan, ReadSpan};
use super::span_walk::SpanWalk;
use crate::error::Result;
use crate::source::{DvdSource, VobSet};

/// Extracts every segment of `plan` that `sink` does not report complete.
pub fn walk_domain<S: DvdSource + ?Sized>(
    source: &S,
    plan: &DomainPlan,
    sink: &mut dyn ExtractSink,
) -> Result<()> {
    let set = VobSet::open(source, plan.input.kind)?;
    let span_len = |s: &ReadSpan| s.ranges.iter().map(SectorRange::len).sum::<u64>();
    let total: u64 = plan.spans.iter().map(span_len).sum();
    let mut done = 0;
    for span in &plan.spans {
        let skip = span.segments.iter().all(|&s| sink.is_complete(plan, s));
        if !skip {
            SpanWalk::new(plan, span, sink)?.run(source, &set, sink, &mut done, total)?;
        }
        if skip {
            done += span_len(span);
        }
        sink.progress(&Progress {
            domain: &plan.input.domain,
            sectors_done: done,
            sectors_total: total,
            skipped: skip,
        });
    }
    Ok(())
}
