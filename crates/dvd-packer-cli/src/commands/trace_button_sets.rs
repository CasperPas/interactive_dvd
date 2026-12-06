//! Button sets for `trace`, read from the NAV packs of each cell.
//!
//! For every timeline unit the VOBUs inside its sector range are read in
//! order (at most [`VOBU_SCAN_LIMIT`]) until one carries highlight
//! information; that HLI becomes the unit's only button set, valid from that
//! VOBU to the cell end (sector units). This is enough to drive menus in a
//! trace; the full time-ranged collection belongs to the extraction stage.

use std::collections::BTreeMap;

use anyhow::Context;
use dvd_core::manifest::{Button, ButtonNav, ButtonSet, Manifest, TimelineRange};
use dvd_core::vm::VmCommand;
use dvd_parser::Disc;
use dvd_parser::source::{DvdSource, VobSet, VobSetKind};
use dvd_parser::vob::{Highlight, parse_pci, split_nav_pack};

/// VOBUs read per cell while looking for highlight information.
const VOBU_SCAN_LIMIT: usize = 32;
const SECTOR: usize = 2048;

/// Collects one button set per timeline unit that has buttons.
pub fn collect_button_sets(
    source: &dyn DvdSource,
    disc: &Disc,
    manifest: &Manifest,
) -> anyhow::Result<Vec<ButtonSet>> {
    let mut by_domain: BTreeMap<&str, Vec<(&String, &TimelineRange)>> = BTreeMap::new();
    for (key, range) in &manifest.timeline {
        let domain = key.split('/').next().unwrap_or_default();
        by_domain.entry(domain).or_default().push((key, range));
    }
    let mut sets = Vec::new();
    for (domain, units) in by_domain {
        let Some((kind, vobus)) = domain_vob_set(disc, domain) else {
            continue;
        };
        let set =
            VobSet::open(source, kind).with_context(|| format!("opening VOBs of {domain}"))?;
        for (key, range) in units {
            if let Some(bs) = first_highlight(source, &set, vobus, key, range)? {
                sets.push(bs);
            }
        }
    }
    Ok(sets)
}

/// VOB set and VOBU start sectors of a domain id.
fn domain_vob_set<'a>(disc: &'a Disc, domain: &str) -> Option<(VobSetKind, &'a [u32])> {
    if domain == "vmgm" {
        return Some((VobSetKind::VmgMenu, &disc.vmg.menu_vobu_addresses));
    }
    let rest = domain.strip_prefix("vts")?;
    let (number, kind) = rest.split_at(rest.len().checked_sub(1)?);
    let number: u8 = number.parse().ok()?;
    let vts = disc.title_sets.iter().find(|v| v.number == number)?;
    match kind {
        "m" => Some((VobSetKind::VtsMenu(number), &vts.menu_vobu_addresses)),
        "t" => Some((VobSetKind::VtsTitle(number), &vts.title_vobu_addresses)),
        _ => None,
    }
}

fn first_highlight(
    source: &dyn DvdSource,
    set: &VobSet,
    vobus: &[u32],
    key: &str,
    range: &TimelineRange,
) -> anyhow::Result<Option<ButtonSet>> {
    let (start, end) = (range.start as u32, range.end as u32);
    let first = vobus.partition_point(|&s| s < start);
    let mut buf = vec![0u8; SECTOR];
    for &sector in vobus[first..]
        .iter()
        .take_while(|&&s| s < end)
        .take(VOBU_SCAN_LIMIT)
    {
        set.read_sectors(source, sector, &mut buf)
            .with_context(|| format!("reading NAV pack at sector {sector} of {key}"))?;
        let highlight = split_nav_pack(&buf)
            .and_then(|nav| parse_pci(nav.pci))
            .and_then(|p| p.highlight);
        if let Some(hl) = highlight {
            return Ok(Some(button_set(
                key,
                f64::from(sector - start),
                range.end - range.start,
                &hl,
            )));
        }
    }
    Ok(None)
}

fn button_set(key: &str, from: f64, to: f64, hl: &Highlight) -> ButtonSet {
    ButtonSet {
        cell_ref: key.to_owned(),
        from,
        to,
        base: None,
        forced_select: hl.forced_select,
        forced_action: hl.forced_action,
        buttons: (1u8..)
            .zip(&hl.buttons)
            .map(|(id, b)| Button {
                id,
                rect: [b.x_start, b.y_start, b.x_end, b.y_end],
                auto_action: b.auto_action,
                nav: ButtonNav {
                    up: b.up,
                    down: b.down,
                    left: b.left,
                    right: b.right,
                },
                select: None,
                action: None,
                cmd: VmCommand::new(b.command.0),
            })
            .collect(),
    }
}
