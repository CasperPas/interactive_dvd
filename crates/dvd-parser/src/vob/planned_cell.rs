//! Unique cells of a domain as extraction sees them: their C_ADT sector
//! ranges plus the flags and presentation data taken from the PGCs.

use std::collections::BTreeMap;

use serde::Serialize;

use super::disc_domains::DomainInput;
use crate::model::{BlockType, CellAddress, PaletteEntry};

/// An inclusive range of sectors relative to the domain's VOB set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct SectorRange {
    pub first: u32,
    pub last: u32,
}

impl SectorRange {
    /// Number of sectors in the range.
    pub fn len(&self) -> u64 {
        u64::from(self.last) - u64::from(self.first) + 1
    }

    /// Always false: a range holds at least one sector.
    pub fn is_empty(&self) -> bool {
        false
    }
}

/// How a cell is presented by the first PGC that plays it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CellPresentation {
    /// The PGC's 16-colour subpicture palette (Y, Cr, Cb).
    pub palette: Vec<PaletteEntry>,
    /// Physical subpicture stream shown with buttons at full-frame display.
    pub subpicture_stream: u8,
}

/// One unique (VOB ID, Cell ID) of a domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedCell {
    pub vob_id: u16,
    pub cell_id: u8,
    /// C_ADT ranges of the cell, sorted, adjacent pieces merged.
    pub ranges: Vec<SectorRange>,
    /// Member of an angle block in some PGC.
    pub angle: bool,
    /// Played by at least one PGC (unreferenced cells are still extracted).
    pub referenced: bool,
    /// Playback time from the first PGC that plays the cell.
    pub ifo_duration_ms: Option<u64>,
    pub presentation: Option<CellPresentation>,
}

impl PlannedCell {
    pub fn first_sector(&self) -> u32 {
        self.ranges.first().map_or(0, |r| r.first)
    }
    pub fn last_sector(&self) -> u32 {
        self.ranges.last().map_or(0, |r| r.last)
    }
    /// Total number of sectors over all ranges.
    pub fn sector_count(&self) -> u64 {
        self.ranges.iter().map(SectorRange::len).sum()
    }
}

/// Unique cells of the domain's C_ADT with their PGC-derived flags, sorted
/// by first sector.
pub(super) fn collect_cells(input: &DomainInput, warnings: &mut Vec<String>) -> Vec<PlannedCell> {
    let mut by_id: BTreeMap<(u16, u8), Vec<SectorRange>> = BTreeMap::new();
    for &CellAddress {
        vob_id,
        cell_id,
        first_sector,
        last_sector,
    } in &input.addresses
    {
        if first_sector > last_sector {
            warnings.push(format!(
                "C_ADT entry v{vob_id}c{cell_id} has reversed range {first_sector}..{last_sector}; skipped"
            ));
            continue;
        }
        by_id
            .entry((vob_id, cell_id))
            .or_default()
            .push(SectorRange {
                first: first_sector,
                last: last_sector,
            });
    }
    let mut cells: Vec<PlannedCell> = by_id
        .into_iter()
        .map(|((vob_id, cell_id), ranges)| PlannedCell {
            vob_id,
            cell_id,
            ranges: merge_ranges(ranges),
            angle: false,
            referenced: false,
            ifo_duration_ms: None,
            presentation: None,
        })
        .collect();
    apply_pgc_flags(input, &mut cells);
    cells.sort_by_key(|c| (c.first_sector(), c.vob_id, c.cell_id));
    cells
}

fn merge_ranges(mut ranges: Vec<SectorRange>) -> Vec<SectorRange> {
    ranges.sort();
    let mut out: Vec<SectorRange> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match out.last_mut() {
            Some(prev) if u64::from(r.first) <= u64::from(prev.last) + 1 => {
                prev.last = prev.last.max(r.last);
            }
            _ => out.push(r),
        }
    }
    out
}

/// Marks referenced and angle cells and takes presentation data from the
/// first PGC that plays each cell.
fn apply_pgc_flags(input: &DomainInput, cells: &mut [PlannedCell]) {
    for pgc in &input.pgcs {
        for (playback, pos) in pgc.cells.iter().zip(&pgc.cell_positions) {
            let Some(cell) = cells
                .iter_mut()
                .find(|c| c.vob_id == pos.vob_id && c.cell_id == pos.cell_id)
            else {
                continue;
            };
            cell.angle |= playback.block_type == BlockType::Angle;
            if !cell.referenced {
                cell.referenced = true;
                cell.ifo_duration_ms = Some(playback.playback_time.as_millis());
                cell.presentation = Some(CellPresentation {
                    palette: pgc.palette.clone(),
                    subpicture_stream: input.button_subpicture_stream(pgc),
                });
            }
        }
    }
}
