//! One pass over a read span: routes each pack to its segment and cell,
//! feeds the per-cell button set collectors and SPU assemblers, and reports
//! everything to the sink. See [`walk_domain`](super::walk_domain).

use super::extract_events::{CellState, ExtractSink, Progress, SegmentSummary};
use super::planned_cell::{PlannedCell, SectorRange};
use super::segment_plan::{DomainPlan, ReadSpan};
use super::{PACK_SIZE, parse_dsi, parse_pci, pes_packets, split_nav_pack};
use crate::error::Result;
use crate::source::{DvdSource, VobSet};

/// Sectors read per call (128 KiB).
const CHUNK_SECTORS: u32 = 64;
const SECTOR: usize = PACK_SIZE;

/// State of one span walk; `cells[p]` belongs to `span.segments[p]`.
pub(super) struct SpanWalk<'p> {
    plan: &'p DomainPlan,
    span: &'p ReadSpan,
    cells: Vec<Vec<CellState>>,
    summaries: Vec<SegmentSummary>,
    /// Destination of non-NAV packs: (position in span, cell index).
    current: Option<(usize, usize)>,
    awaiting_nav: bool,
    /// A skip warning was already given for the current piece.
    piece_warned: bool,
    unrouted: u64,
}

impl<'p> SpanWalk<'p> {
    pub(super) fn new(
        plan: &'p DomainPlan,
        span: &'p ReadSpan,
        sink: &mut dyn ExtractSink,
    ) -> Result<Self> {
        let mut cells = Vec::new();
        for &s in &span.segments {
            sink.begin_segment(plan, s)?;
            let new = |c: &PlannedCell| CellState::new(c.vob_id, c.cell_id);
            cells.push(plan.segments[s].cells.iter().map(new).collect());
        }
        Ok(Self {
            plan,
            span,
            summaries: vec![SegmentSummary::default(); span.segments.len()],
            cells,
            current: None,
            awaiting_nav: true,
            piece_warned: false,
            unrouted: 0,
        })
    }

    pub(super) fn run<S: DvdSource + ?Sized>(
        mut self,
        source: &S,
        set: &VobSet,
        sink: &mut dyn ExtractSink,
        done: &mut u64,
        total: u64,
    ) -> Result<()> {
        // Pieces in read order, each with its owning cell for direct spans.
        let pieces: Vec<(SectorRange, Option<usize>)> = if self.span.routed {
            self.span.ranges.iter().map(|&r| (r, None)).collect()
        } else {
            let seg = &self.plan.segments[self.span.segments[0]];
            (seg.cells.iter().enumerate())
                .flat_map(|(ci, c)| c.ranges.iter().map(move |&r| (r, Some(ci))))
                .collect()
        };
        let mut buf = vec![0u8; CHUNK_SECTORS as usize * SECTOR];
        for (range, owner) in pieces {
            self.awaiting_nav = true;
            self.piece_warned = false;
            let mut sector = range.first;
            while sector <= range.last {
                let n = (range.last - sector + 1).min(CHUNK_SECTORS);
                let chunk = &mut buf[..n as usize * SECTOR];
                set.read_sectors(source, sector, chunk)?;
                for (i, pack) in chunk.as_chunks::<SECTOR>().0.iter().enumerate() {
                    self.handle_pack(sector + i as u32, pack, owner, sink)?;
                }
                *done += u64::from(n);
                sink.progress(&Progress {
                    domain: &self.plan.input.domain,
                    sectors_done: *done,
                    sectors_total: total,
                    skipped: false,
                });
                sector = match sector.checked_add(n) {
                    Some(s) => s,
                    None => break,
                };
            }
        }
        self.finish(sink)
    }

    fn handle_pack(
        &mut self,
        sector: u32,
        pack: &[u8],
        owner: Option<usize>,
        sink: &mut dyn ExtractSink,
    ) -> Result<()> {
        let nav = split_nav_pack(pack).and_then(|n| Some((parse_pci(n.pci)?, parse_dsi(n.dsi)?)));
        let ids = nav.as_ref().map(|(_, d)| (d.vob_id, d.cell_id));
        if let Some(ci) = owner {
            if self.current != Some((0, ci)) {
                self.current = Some((0, ci));
                self.awaiting_nav = true;
            }
            if self.awaiting_nav {
                if nav.is_none() {
                    self.skip(0, ci, sector);
                    return Ok(());
                }
                self.awaiting_nav = false;
            }
        } else if let Some(ids) = ids {
            self.current = self.route(ids);
        }
        let Some((p, ci)) = self.current else {
            self.unrouted += 1;
            return Ok(());
        };
        let segment = self.span.segments[p];
        let state = &mut self.cells[p][ci];
        if let Some((pci, _)) = &nav {
            let s = &mut state.summary;
            s.nav_packs += 1;
            s.first_ptm.get_or_insert(pci.vobu_start_ptm);
            s.last_ptm = Some(pci.vobu_end_ptm);
            if ids != Some((s.vob_id, s.cell_id)) {
                s.nav_id_mismatches += 1;
            }
            if let Some(set) = state.collector.vobu(pci) {
                sink.button_set(segment, ci, set)?;
            }
        }
        state.summary.sectors += 1;
        self.summaries[p].sectors_written += 1;
        for pes in pes_packets(pack) {
            self.summaries[p].streams.insert(pes.elementary_stream());
            if let Some(unit) = state.spu.push(&pes) {
                sink.subpicture(segment, ci, unit)?;
            }
        }
        sink.pack(segment, ci, pack)
    }

    /// Position in the span and cell index of the cell with these IDs.
    fn route(&self, (vob_id, cell_id): (u16, u8)) -> Option<(usize, usize)> {
        self.span.segments.iter().enumerate().find_map(|(p, &s)| {
            let cells = &self.plan.segments[s].cells;
            let ci = cells
                .iter()
                .position(|c| c.vob_id == vob_id && c.cell_id == cell_id)?;
            Some((p, ci))
        })
    }

    fn skip(&mut self, p: usize, ci: usize, sector: u32) {
        let summary = &mut self.summaries[p];
        if !self.piece_warned {
            self.piece_warned = true;
            let cell = &self.cells[p][ci].summary;
            summary.warnings.push(format!(
                "v{}c{}: sector {sector} is not led by a NAV pack; skipped until the next NAV pack",
                cell.vob_id, cell.cell_id
            ));
        }
        summary.sectors_skipped += 1;
    }

    /// Closes open button sets and reports every segment of the span.
    fn finish(mut self, sink: &mut dyn ExtractSink) -> Result<()> {
        if self.unrouted > 0 {
            self.summaries[0].sectors_skipped += self.unrouted;
            self.summaries[0].warnings.push(format!(
                "{} sectors in VOBUs whose NAV IDs match no cell of this span were skipped",
                self.unrouted
            ));
        }
        for (p, cells) in self.cells.into_iter().enumerate() {
            let segment = self.span.segments[p];
            let mut summary = std::mem::take(&mut self.summaries[p]);
            for (ci, mut state) in cells.into_iter().enumerate() {
                if let Some(end) = state.summary.last_ptm
                    && let Some(set) = state.collector.finish(end)
                {
                    sink.button_set(segment, ci, set)?;
                }
                state.summary.spu_units_dropped = state.spu.dropped;
                summary.cells.push(state.summary);
            }
            sink.end_segment(segment, summary)?;
        }
        Ok(())
    }
}
