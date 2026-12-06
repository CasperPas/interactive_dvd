//! What the VOB walker reports to its caller: the sink trait it calls for
//! every routed pack, subpicture unit and button set, plus progress events
//! and per-segment summaries.

use std::collections::BTreeSet;

use serde::Serialize;

use super::button_set_collector::CollectedButtonSet;
use super::pack_reader::ElementaryStream;
use super::segment_plan::DomainPlan;
use super::subpicture_demux::SpuPacket;
use crate::error::Result;

/// Receives the output of [`walk_domain`](super::walk_domain).
///
/// `segment` arguments index [`DomainPlan::segments`]; `cell` arguments
/// index that segment's `cells`. Calls for one segment arrive in disc order
/// between `begin_segment` and `end_segment`; the segments of an
/// interleaved span are open at the same time.
pub trait ExtractSink {
    /// True when the segment was finished by an earlier run; a span is
    /// skipped when all its segments are complete.
    fn is_complete(&mut self, plan: &DomainPlan, segment: usize) -> bool;
    fn begin_segment(&mut self, plan: &DomainPlan, segment: usize) -> Result<()>;
    /// One 2048-byte pack that belongs to the segment.
    fn pack(&mut self, segment: usize, cell: usize, pack: &[u8]) -> Result<()>;
    fn subpicture(&mut self, segment: usize, cell: usize, unit: SpuPacket) -> Result<()>;
    fn button_set(&mut self, segment: usize, cell: usize, set: CollectedButtonSet) -> Result<()>;
    fn end_segment(&mut self, segment: usize, summary: SegmentSummary) -> Result<()>;
    fn progress(&mut self, progress: &Progress<'_>);
}

/// Extraction progress of one domain, in sectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress<'a> {
    pub domain: &'a str,
    pub sectors_done: u64,
    pub sectors_total: u64,
    /// Span skipped because its segments were complete.
    pub skipped: bool,
}

/// What was written for one segment.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SegmentSummary {
    pub cells: Vec<CellSummary>,
    /// Elementary streams met in the segment's packs.
    pub streams: BTreeSet<ElementaryStream>,
    pub sectors_written: u64,
    /// Sectors inside the segment's ranges that were not written (no NAV
    /// pack led to them, or routed to no known cell).
    pub sectors_skipped: u64,
    pub warnings: Vec<String>,
}

/// What was written for one cell.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CellSummary {
    pub vob_id: u16,
    pub cell_id: u8,
    pub sectors: u64,
    pub nav_packs: u32,
    /// Start PTM of the first VOBU and end PTM of the last (90 kHz).
    pub first_ptm: Option<u32>,
    pub last_ptm: Option<u32>,
    /// NAV packs whose DSI names another (VOB ID, Cell ID) than the C_ADT.
    pub nav_id_mismatches: u32,
    pub spu_units_dropped: u32,
}

/// Running state of one cell during the walk.
#[derive(Debug, Clone)]
pub(super) struct CellState {
    pub summary: CellSummary,
    pub collector: super::ButtonSetCollector,
    pub spu: super::SpuAssembler,
}

impl CellState {
    pub fn new(vob_id: u16, cell_id: u8) -> Self {
        Self {
            summary: CellSummary {
                vob_id,
                cell_id,
                ..CellSummary::default()
            },
            collector: super::ButtonSetCollector::new(vob_id, cell_id),
            spu: super::SpuAssembler::new(),
        }
    }
}
