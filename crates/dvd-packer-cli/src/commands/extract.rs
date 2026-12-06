//! `extract`: walk the VOBs of a DVD-Video source into a work directory
//! (pipeline steps 3 and 4: VOB walker and subpicture renderer).
//!
//! Work directory layout:
//! - `segments/<domain>-v<vob>-c<first>..<last>.vob`: program stream per
//!   segment, plus `<same>.json` and `<same>.sp<n>.idx/.sub` per title
//!   subpicture stream;
//! - `overlays/`: content-named PNGs (staging for the zip);
//! - `button-sets.json`, `overlays.zip`, `sector-map.json`.
//!
//! Segments already complete in the work directory are skipped, so an
//! interrupted run resumes where it stopped.

use std::path::Path;
use std::time::Instant;

use anyhow::Context;
use dvd_parser::vob::{disc_domains, plan_domain_with_probe, walk_domain};
use dvd_spu::OverlayStore;

use super::extract_outputs::write_outputs;
use super::extract_sink::WorkDirSink;

/// Options of the `extract` subcommand.
#[derive(Debug, Clone, Copy)]
pub struct ExtractOptions<'a> {
    pub source: &'a Path,
    pub out: &'a Path,
    /// Run ffprobe over every segment afterwards.
    pub probe: bool,
}

/// Runs the `extract` subcommand.
pub fn run(opts: &ExtractOptions<'_>) -> anyhow::Result<()> {
    let started = Instant::now();
    let source = dvd_parser::open(opts.source)
        .with_context(|| format!("cannot open DVD-Video source {}", opts.source.display()))?;
    let disc = dvd_parser::parse_disc(source.as_ref()).context("cannot parse the IFO files")?;
    let segments_dir = opts.out.join("segments");
    std::fs::create_dir_all(&segments_dir)
        .with_context(|| format!("creating {}", segments_dir.display()))?;
    let store = OverlayStore::open(&opts.out.join("overlays")).context("creating overlays/")?;

    let mut plans = Vec::new();
    for input in disc_domains(&disc) {
        let plan = plan_domain_with_probe(source.as_ref(), input)?;
        println!(
            "plan {}: {} cells in {} segments ({} routed)",
            plan.input.domain,
            plan.segments.iter().map(|s| s.cells.len()).sum::<usize>(),
            plan.segments.len(),
            plan.segments.iter().filter(|s| s.routed).count()
        );
        plan.warnings
            .iter()
            .for_each(|w| println!("  warning: {w}"));
        plans.push(plan);
    }
    for plan in &plans {
        let mut sink = WorkDirSink::new(&segments_dir, plan, &store);
        walk_domain(source.as_ref(), plan, &mut sink)
            .with_context(|| format!("extracting {}", plan.input.domain))?;
    }
    let report = write_outputs(opts.out, &plans, &store)?;
    report.lines.iter().for_each(|l| println!("{l}"));
    for r in &report.records {
        r.warnings
            .iter()
            .for_each(|w| println!("warning {}: {w}", r.name));
    }
    if opts.probe {
        let outliers = super::extract_probe::probe_segments(&segments_dir, &report.records)?;
        println!("ffprobe outliers: {outliers}");
    }
    println!(
        "extract finished in {:.1} s",
        started.elapsed().as_secs_f64()
    );
    if !report.problems.is_empty() {
        report
            .problems
            .iter()
            .for_each(|p| println!("PROBLEM: {p}"));
        anyhow::bail!("{} consistency problems", report.problems.len());
    }
    Ok(())
}
