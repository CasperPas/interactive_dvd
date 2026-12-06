//! Timestamp continuity across a cell boundary, used by segment planning:
//! two cells may share a segment only when the first VOBU of the next cell
//! starts at the end PTM of the previous cell's last VOBU.

use super::planned_cell::PlannedCell;
use super::segment_plan::{DomainPlan, plan_domain};
use super::{DomainInput, PACK_SIZE, Pci, parse_pci, split_nav_pack};
use crate::error::Result;
use crate::source::{DvdSource, VobSet};

/// Plans `input`, probing the NAV packs at every candidate cell boundary.
pub fn plan_domain_with_probe<S: DvdSource + ?Sized>(
    source: &S,
    input: DomainInput,
) -> Result<DomainPlan> {
    let set = VobSet::open(source, input.kind)?;
    let vobus = input.vobu_starts.clone();
    let mut probe =
        |prev: &PlannedCell, next: &PlannedCell| pts_continuous(source, &set, &vobus, prev, next);
    Ok(plan_domain(input, &mut probe))
}

/// True when `next` starts at the PTM where `prev` ends. Unreadable or
/// missing NAV packs count as a discontinuity (the safe choice: a split).
pub fn pts_continuous<S: DvdSource + ?Sized>(
    source: &S,
    set: &VobSet,
    vobu_starts: &[u32],
    prev: &PlannedCell,
    next: &PlannedCell,
) -> bool {
    let last_vobu = vobu_starts
        .partition_point(|&s| s <= prev.last_sector())
        .checked_sub(1)
        .map(|i| vobu_starts[i])
        .filter(|&s| s >= prev.first_sector());
    let Some(last_vobu) = last_vobu else {
        return false;
    };
    match (
        read_pci(source, set, last_vobu),
        read_pci(source, set, next.first_sector()),
    ) {
        (Some(a), Some(b)) => a.vobu_end_ptm == b.vobu_start_ptm,
        _ => false,
    }
}

fn read_pci<S: DvdSource + ?Sized>(source: &S, set: &VobSet, sector: u32) -> Option<Pci> {
    let mut buf = [0u8; PACK_SIZE];
    set.read_sectors(source, sector, &mut buf).ok()?;
    parse_pci(split_nav_pack(&buf)?.pci)
}
