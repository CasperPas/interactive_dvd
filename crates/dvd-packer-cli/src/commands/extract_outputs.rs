//! Whole-disc outputs of extraction, written after every domain was walked:
//! `button-sets.json`, `sector-map.json` and `overlays.zip`, plus the
//! consistency checks printed at the end of `extract`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use anyhow::Context;
use dvd_core::manifest::timeline_key;
use dvd_parser::vob::{DomainPlan, PACK_SIZE, split_nav_pack};
use dvd_spu::OverlayStore;

use super::extract_records::{SectorMap, SectorMapEntry, SegmentRecord, range_pairs};

/// Result of the consistency checks.
#[derive(Debug, Default)]
pub struct ExtractReport {
    pub records: Vec<SegmentRecord>,
    pub lines: Vec<String>,
    pub problems: Vec<String>,
}

/// Reads every segment record, writes the disc-level files and checks
/// sector totals, cell uniqueness and NAV-pack starts.
pub fn write_outputs(
    work: &Path,
    plans: &[DomainPlan],
    store: &OverlayStore,
) -> anyhow::Result<ExtractReport> {
    let segments_dir = work.join("segments");
    let mut report = ExtractReport::default();
    let mut sector_map = SectorMap::new();
    for plan in plans {
        let domain = &plan.input.domain;
        for seg in &plan.segments {
            let path = segments_dir.join(format!("{}.json", seg.name));
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            let record: SegmentRecord = serde_json::from_slice(&bytes)
                .with_context(|| format!("parsing {}", path.display()))?;
            for c in &seg.cells {
                sector_map.insert(
                    timeline_key(domain, c.vob_id, c.cell_id),
                    SectorMapEntry {
                        domain: domain.clone(),
                        vob: c.vob_id,
                        cell: c.cell_id,
                        segment: seg.name.clone(),
                        ranges: range_pairs(&c.ranges),
                        referenced: c.referenced,
                        angle: c.angle,
                    },
                );
            }
            report.records.push(record);
        }
        check_domain(plan, &mut report);
    }
    check_cells_once(plans, &mut report);
    check_nav_starts(&segments_dir, &mut report)?;

    let sets: Vec<_> = report
        .records
        .iter()
        .flat_map(|r| r.button_sets.clone())
        .collect();
    let mut images = BTreeSet::new();
    for s in &sets {
        images.extend(s.set.base.clone());
        for b in &s.set.buttons {
            images.extend(b.select.clone().into_iter().chain(b.action.clone()));
        }
    }
    write_json(&work.join("button-sets.json"), &sets)?;
    write_json(&work.join("sector-map.json"), &sector_map)?;
    store
        .write_zip(&images, &work.join("overlays.zip"))
        .context("writing overlays.zip")?;
    report.lines.push(format!(
        "button sets: {}, overlay images: {} (deduplicated), segments: {}",
        sets.len(),
        images.len(),
        report.records.len()
    ));
    Ok(report)
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> anyhow::Result<()> {
    let part = path.with_extension("json.part");
    std::fs::write(&part, serde_json::to_vec_pretty(value)?)
        .with_context(|| format!("writing {}", part.display()))?;
    std::fs::rename(&part, path).with_context(|| format!("writing {}", path.display()))
}

/// Compares the domain's C_ADT sector total with what was written.
fn check_domain(plan: &DomainPlan, report: &mut ExtractReport) {
    let domain = &plan.input.domain;
    let cadt: u64 = plan
        .input
        .addresses
        .iter()
        .filter(|a| a.first_sector <= a.last_sector)
        .map(|a| u64::from(a.last_sector - a.first_sector) + 1)
        .sum();
    let mine = report.records.iter().filter(|r| &r.domain == domain);
    let (written, skipped) = mine.fold((0, 0), |(w, s), r| {
        (w + r.sectors_written, s + r.sectors_skipped)
    });
    report.lines.push(format!(
        "{domain}: C_ADT {cadt} sectors, written {written}, skipped {skipped}, segments {}",
        plan.segments.len()
    ));
    if written + skipped != cadt {
        report.problems.push(format!(
            "{domain}: written + skipped ({}) differs from the C_ADT total ({cadt})",
            written + skipped
        ));
    }
    if skipped > 0 {
        report
            .problems
            .push(format!("{domain}: {skipped} sectors skipped"));
    }
}

/// Every planned cell appears in exactly one segment record.
fn check_cells_once(plans: &[DomainPlan], report: &mut ExtractReport) {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for r in &report.records {
        for c in &r.cells {
            *seen.entry(c.cell_ref.clone()).or_default() += 1;
        }
    }
    let planned: usize = plans
        .iter()
        .flat_map(|p| &p.segments)
        .map(|s| s.cells.len())
        .sum();
    let twice: Vec<_> = seen
        .iter()
        .filter(|&(_, &n)| n > 1)
        .map(|(k, _)| k.clone())
        .collect();
    report.lines.push(format!(
        "unique cells: {} planned, {} extracted, {} extracted more than once",
        planned,
        seen.len(),
        twice.len()
    ));
    if !twice.is_empty() || seen.len() != planned {
        report
            .problems
            .push(format!("cells extracted twice or missing: {twice:?}"));
    }
}

/// Every non-empty segment file starts with a NAV pack.
fn check_nav_starts(dir: &Path, report: &mut ExtractReport) -> anyhow::Result<()> {
    let mut bad = Vec::new();
    for r in report.records.iter().filter(|r| r.sectors_written > 0) {
        let mut first = [0u8; PACK_SIZE];
        std::fs::File::open(dir.join(&r.file))
            .and_then(|mut f| f.read_exact(&mut first))
            .with_context(|| format!("reading {}", r.file))?;
        if split_nav_pack(&first).is_none() {
            bad.push(r.file.clone());
        }
    }
    report.lines.push(format!(
        "segments starting with a NAV pack: {}/{}",
        report
            .records
            .iter()
            .filter(|r| r.sectors_written > 0)
            .count()
            - bad.len(),
        report
            .records
            .iter()
            .filter(|r| r.sectors_written > 0)
            .count()
    ));
    if !bad.is_empty() {
        report
            .problems
            .push(format!("segments not starting with a NAV pack: {bad:?}"));
    }
    Ok(())
}
