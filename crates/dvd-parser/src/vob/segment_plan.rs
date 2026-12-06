//! Cuts a domain's cells into segments: the program streams extraction
//! writes, one per contiguous run of cells.
//!
//! The cell address table (C_ADT) is the authority for which sectors belong
//! to a cell. A segment is a run of cells sharing a VOB ID whose sectors
//! follow each other without a gap and whose timestamps continue across the
//! cell boundary. Angle-block cells always stand alone, and cells whose
//! sector ranges interleave (multi-angle or seamless-branching ILVUs) each
//! get their own segment, filled by routing every VOBU by the VOB/Cell ID in
//! its NAV pack.

use serde::Serialize;

use super::disc_domains::DomainInput;
use super::planned_cell::{PlannedCell, SectorRange, collect_cells};

/// One output program stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Segment {
    /// File stem: `<domain>-v<VOB ID>-c<first cell>..<last cell>`.
    pub name: String,
    pub vob_id: u16,
    pub cells: Vec<PlannedCell>,
    /// Filled by NAV-pack routing out of an interleaved span.
    pub routed: bool,
}

/// Sectors read in one pass, feeding one or more segments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadSpan {
    /// Ranges read in order. Direct spans list each cell's ranges; routed
    /// spans cover the whole interleaved area.
    pub ranges: Vec<SectorRange>,
    /// Indices into [`DomainPlan::segments`].
    pub segments: Vec<usize>,
    pub routed: bool,
}

/// The extraction plan of one domain.
#[derive(Debug, Clone, PartialEq)]
pub struct DomainPlan {
    pub input: DomainInput,
    pub segments: Vec<Segment>,
    pub spans: Vec<ReadSpan>,
    pub warnings: Vec<String>,
}

/// Plans `input`. `continuous(prev, next)` says whether timestamps run on
/// from `prev` into `next` (both contiguous on disc, same VOB ID); a
/// `false` starts a new segment.
pub fn plan_domain(
    input: DomainInput,
    continuous: &mut dyn FnMut(&PlannedCell, &PlannedCell) -> bool,
) -> DomainPlan {
    let mut warnings = Vec::new();
    let cells = collect_cells(&input, &mut warnings);
    let mut segments: Vec<Segment> = Vec::new();
    let mut spans: Vec<ReadSpan> = Vec::new();
    let mut i = 0;
    while i < cells.len() {
        let mut end = i + 1;
        let mut last = cells[i].last_sector();
        while end < cells.len() && cells[end].first_sector() <= last {
            last = last.max(cells[end].last_sector());
            end += 1;
        }
        if end - i > 1 {
            let first = cells[i].first_sector();
            let start = segments.len();
            segments.extend(cells[i..end].iter().map(|c| new_segment(c, true)));
            spans.push(ReadSpan {
                ranges: vec![SectorRange { first, last }],
                segments: (start..segments.len()).collect(),
                routed: true,
            });
        } else {
            let cell = &cells[i];
            match (segments.last_mut(), spans.last_mut()) {
                (Some(seg), Some(span))
                    if !seg.routed && mergeable(seg.cells.last(), cell, continuous) =>
                {
                    seg.cells.push(cell.clone());
                    if let Some(r) = span.ranges.last_mut() {
                        r.last = cell.last_sector();
                    }
                }
                _ => {
                    segments.push(new_segment(cell, false));
                    spans.push(ReadSpan {
                        ranges: cell.ranges.clone(),
                        segments: vec![segments.len() - 1],
                        routed: false,
                    });
                }
            }
        }
        i = end;
    }
    for seg in &mut segments {
        seg.name = segment_name(&input.domain, seg);
    }
    DomainPlan {
        input,
        segments,
        spans,
        warnings,
    }
}

fn new_segment(cell: &PlannedCell, routed: bool) -> Segment {
    Segment {
        name: String::new(),
        vob_id: cell.vob_id,
        cells: vec![cell.clone()],
        routed,
    }
}

/// True when `next` may join the segment that ends with `prev`.
fn mergeable(
    prev: Option<&PlannedCell>,
    next: &PlannedCell,
    continuous: &mut dyn FnMut(&PlannedCell, &PlannedCell) -> bool,
) -> bool {
    let Some(prev) = prev else { return false };
    !prev.angle
        && !next.angle
        && prev.vob_id == next.vob_id
        && prev.ranges.len() == 1
        && next.ranges.len() == 1
        && u64::from(prev.last_sector()) + 1 == u64::from(next.first_sector())
        && continuous(prev, next)
}

fn segment_name(domain: &str, seg: &Segment) -> String {
    let first = seg.cells.first().map_or(0, |c| c.cell_id);
    let last = seg.cells.last().map_or(0, |c| c.cell_id);
    format!("{domain}-v{}-c{first}..{last}", seg.vob_id)
}
