//! Turns the highlight information (HLI) of a cell's VOBUs into time-ranged
//! button sets.
//!
//! The HLI status of each VOBU decides what happens:
//! - 0 (none): the open set ends at this VOBU;
//! - 1 (new): a new set starts unless the content equals the open set
//!   (some discs repeat status 1 with identical data every VOBU);
//! - 2 (same as previous): the open set continues; with no open set the
//!   VOBU's data starts one;
//! - 3 (same except commands): the commands changed, so a new set starts.
//!
//! Times are converted from 90 kHz PTM to seconds relative to the cell
//! start, the start PTM of the cell's first VOBU.

use super::pci::{Highlight, Pci};

/// PTM ticks per second.
const PTM_HZ: f64 = 90_000.0;

/// One button set of a cell, valid over `[from, to)` seconds from the cell start.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectedButtonSet {
    pub vob_id: u16,
    pub cell_id: u8,
    pub from: f64,
    pub to: f64,
    /// Absolute validity in PTM, for matching subpicture units.
    pub start_ptm: u32,
    pub end_ptm: u32,
    pub highlight: Highlight,
}

/// Collects the button sets of one cell, VOBU by VOBU.
#[derive(Debug, Clone)]
pub struct ButtonSetCollector {
    vob_id: u16,
    cell_id: u8,
    cell_start: Option<u32>,
    open: Option<Highlight>,
}

impl ButtonSetCollector {
    pub fn new(vob_id: u16, cell_id: u8) -> Self {
        Self {
            vob_id,
            cell_id,
            cell_start: None,
            open: None,
        }
    }

    /// Feeds the PCI of the next VOBU of the cell; returns the set this
    /// VOBU closed, if any.
    pub fn vobu(&mut self, pci: &Pci) -> Option<CollectedButtonSet> {
        let now = pci.vobu_start_ptm;
        self.cell_start.get_or_insert(now);
        match &pci.highlight {
            None => self.close(now),
            Some(hl) if hl.status == 2 && self.open.is_some() => None,
            Some(hl) => {
                if self.open.as_ref().is_some_and(|o| o.same_content(hl)) {
                    return None;
                }
                let closed = self.close(now);
                self.open = Some(hl.clone());
                closed
            }
        }
    }

    /// Ends the cell at `cell_end_ptm` (end PTM of its last VOBU) and
    /// returns the set still open, if any.
    pub fn finish(&mut self, cell_end_ptm: u32) -> Option<CollectedButtonSet> {
        self.close(cell_end_ptm)
    }

    /// Closes the open set at `at`, clipped to the HLI end time; sets that
    /// end up empty are dropped.
    fn close(&mut self, at: u32) -> Option<CollectedButtonSet> {
        let hl = self.open.take()?;
        let cell_start = self.cell_start.unwrap_or(at);
        let start = hl.start_ptm.max(cell_start);
        let end = at.min(hl.end_ptm);
        if end <= start {
            return None;
        }
        let seconds = |ptm: u32| f64::from(ptm - cell_start) / PTM_HZ;
        Some(CollectedButtonSet {
            vob_id: self.vob_id,
            cell_id: self.cell_id,
            from: seconds(start),
            to: seconds(end),
            start_ptm: start,
            end_ptm: end,
            highlight: hl,
        })
    }
}
