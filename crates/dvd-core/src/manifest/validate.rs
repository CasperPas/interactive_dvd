//! Checks a final manifest: the packer before writing it into a pack, the
//! player before trusting the one it read from a file.
//!
//! - format version ([`validate`] only) and timeline unit (seconds);
//! - every timeline range is finite and non-empty;
//! - every PGC cell and button set refers to a timeline unit;
//! - PGC links and chapters name existing PGCs and programs;
//! - every track number exists in the file and is used once;
//! - every button number fits SPRM 8;
//! - every overlay image named exists in `overlays.zip`;
//! - a VM dry run from first play reaches a still, a menu or a title.

use std::collections::BTreeSet;

use super::timeline::TimelineUnit;
use super::{ButtonSet, FORMAT_VERSION, Manifest};
use crate::vm::registers::MAX_BUTTON;

/// Facts about the output file the manifest is checked against; `None`
/// skips the corresponding check.
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidationContext<'a> {
    /// Entry names of `overlays.zip`.
    pub overlay_names: Option<&'a BTreeSet<String>>,
    /// Track numbers present in the Matroska file.
    pub track_numbers: Option<&'a BTreeSet<u32>>,
}

/// Checks a manifest this program wrote: its version must be exactly
/// [`FORMAT_VERSION`]. Returns every problem found; an empty list means the
/// manifest is valid.
pub fn validate(m: &Manifest, ctx: &ValidationContext<'_>) -> Vec<String> {
    let mut issues = Vec::new();
    if m.format_version != FORMAT_VERSION {
        issues.push(format!("format_version is {:?}", m.format_version));
    }
    issues.extend(validate_contents(m, ctx));
    issues
}

/// [`validate`] without the version check, for readers that decide
/// themselves which versions they accept.
pub fn validate_contents(m: &Manifest, ctx: &ValidationContext<'_>) -> Vec<String> {
    let mut issues = Vec::new();
    if m.timeline_unit != TimelineUnit::Seconds {
        issues.push("timeline is not in seconds".to_owned());
    }
    for (key, r) in &m.timeline {
        if !(r.start.is_finite() && r.end.is_finite() && r.start >= 0.0 && r.start < r.end) {
            issues.push(format!("timeline {key}: empty or invalid range {r:?}"));
        }
    }
    check_references(m, &mut issues);
    check_tracks(m, ctx, &mut issues);
    for set in &m.button_sets {
        check_button_numbers(set, &mut issues);
    }
    if let Some(names) = ctx.overlay_names {
        for set in &m.button_sets {
            let images = set.base.iter().chain(
                set.buttons
                    .iter()
                    .flat_map(|b| b.select.iter().chain(&b.action)),
            );
            for name in images.filter(|n| !names.contains(*n)) {
                issues.push(format!("button set of {}: no overlay {name}", set.cell_ref));
            }
        }
    }
    if let Err(e) = super::validate_dry_run::dry_run(m) {
        issues.push(format!("VM dry run from first play: {e}"));
    }
    issues
}

fn check_references(m: &Manifest, issues: &mut Vec<String>) {
    for (key, pgc) in &m.pgcs {
        for cell in pgc
            .cells
            .iter()
            .filter(|c| !m.timeline.contains_key(&c.cell_ref))
        {
            issues.push(format!(
                "PGC {key}: cell {} has no timeline entry",
                cell.cell_ref
            ));
        }
        for link in [&pgc.next, &pgc.prev, &pgc.goup].into_iter().flatten() {
            if !m.pgcs.contains_key(link) {
                issues.push(format!("PGC {key}: link to missing PGC {link}"));
            }
        }
    }
    for set in &m.button_sets {
        match m.timeline.get(&set.cell_ref) {
            None => issues.push(format!("button set: no timeline entry {}", set.cell_ref)),
            // Times are whole milliseconds; allow for the binary rounding
            // of `end - start`.
            Some(r)
                if !(set.from >= 0.0 && set.from < set.to && set.to <= r.end - r.start + 5e-4) =>
            {
                issues.push(format!(
                    "button set of {}: [{}, {}) outside the cell",
                    set.cell_ref, set.from, set.to
                ));
            }
            Some(_) => {}
        }
    }
    for title in m.titles.iter().filter(|t| !t.skipped) {
        if title.ptt.is_empty() {
            issues.push(format!("title {}: no chapters", title.ttn));
        }
        for (n, part) in (1..).zip(&title.ptt) {
            let ok = m.pgcs.get(&part.pgc).is_some_and(|p| {
                usize::from(part.pg) >= 1 && usize::from(part.pg) <= p.programs.len()
            });
            if !ok {
                issues.push(format!(
                    "title {} chapter {n}: PGC {} program {} missing",
                    title.ttn, part.pgc, part.pg
                ));
            }
        }
    }
}

/// SPRM 8 holds the button number in six bits; a larger number would be cut
/// when the VM stores it. Numbers that fit but name no button of the set are
/// legal: the VM ignores them or selects button 1, and real discs have them.
fn check_button_numbers(set: &ButtonSet, issues: &mut Vec<String>) {
    let mut report = |what: String| {
        issues.push(format!(
            "button set of {}: {what}, the limit is {MAX_BUTTON}",
            set.cell_ref
        ));
    };
    if set.buttons.len() > usize::from(MAX_BUTTON) {
        report(format!("{} buttons", set.buttons.len()));
    }
    for (name, n) in [
        ("forced_select", set.forced_select),
        ("forced_action", set.forced_action),
    ] {
        if n > MAX_BUTTON {
            report(format!("{name} is {n}"));
        }
    }
    for b in &set.buttons {
        let nav = [b.nav.up, b.nav.down, b.nav.left, b.nav.right];
        if let Some(n) = nav.into_iter().chain([b.id]).find(|&n| n > MAX_BUTTON) {
            report(format!("button {} uses number {n}", b.id));
        }
    }
}

fn check_tracks(m: &Manifest, ctx: &ValidationContext<'_>, issues: &mut Vec<String>) {
    let mut used = BTreeSet::new();
    let video = m.video.as_ref().map(|v| v.track);
    if video.is_none() {
        issues.push("no video track".to_owned());
    }
    let numbers = m
        .tracks
        .values()
        .flat_map(|t| t.audio.values().chain(t.subpicture.values()))
        .copied()
        .chain(video);
    for n in numbers {
        if !used.insert(n) {
            issues.push(format!("track {n} is used twice"));
        }
        if ctx
            .track_numbers
            .is_some_and(|present| !present.contains(&n))
        {
            issues.push(format!("track {n} is not in the file"));
        }
    }
    for domain in m.tracks.keys().filter(|d| !m.domains.contains_key(*d)) {
        issues.push(format!("tracks of unknown domain {domain}"));
    }
}
