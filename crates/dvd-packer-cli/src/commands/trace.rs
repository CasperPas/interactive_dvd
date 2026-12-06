//! `trace`: run scenario scripts through the navigation VM and write JSONL.
//!
//! The manifest comes from the IFO tables ([`build_navigation`]) plus one
//! button set per cell read from its NAV packs. Each scenario run writes
//! `<out>/<label>.jsonl` (format: `dvd_core::trace`). A run that ends early
//! (an unmet wait) is reported on stderr and keeps the lines written so far.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use dvd_core::manifest::build_navigation;
use dvd_core::trace::{parse_scenario, run_scenario};

use super::trace_button_sets::collect_button_sets;

/// Options of the `trace` subcommand.
#[derive(Debug)]
pub struct TraceOptions<'a> {
    pub source: &'a Path,
    /// Scenario files, or directories whose `*.txt` files are all used.
    pub scenarios: &'a [PathBuf],
    pub out_dir: &'a Path,
    pub seed: u64,
    pub registers: bool,
}

/// Runs the `trace` subcommand.
pub fn run(opts: &TraceOptions<'_>) -> anyhow::Result<()> {
    let source = dvd_parser::open(opts.source)
        .with_context(|| format!("cannot open DVD-Video source {}", opts.source.display()))?;
    let disc = dvd_parser::parse_disc(source.as_ref())
        .with_context(|| format!("cannot parse {}", opts.source.display()))?;
    let mut manifest = build_navigation(&disc);
    manifest.button_sets = collect_button_sets(source.as_ref(), &disc, &manifest)?;
    let manifest = Arc::new(manifest);

    std::fs::create_dir_all(opts.out_dir)
        .with_context(|| format!("cannot create {}", opts.out_dir.display()))?;
    for path in scenario_files(opts.scenarios)? {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read scenario {}", path.display()))?;
        let name = path
            .file_stem()
            .map_or_else(|| "scenario".into(), |s| s.to_string_lossy());
        let scenario = parse_scenario(&name, &text)?;
        for run in run_scenario(&manifest, &scenario, opts.seed, opts.registers) {
            let out_path = opts.out_dir.join(format!("{}.jsonl", run.label));
            let mut out = BufWriter::new(
                File::create(&out_path)
                    .with_context(|| format!("cannot create {}", out_path.display()))?,
            );
            for line in &run.lines {
                line.write_jsonl(&mut out)?;
            }
            out.flush()?;
            println!(
                "{}: {} line(s) -> {}",
                run.label,
                run.lines.len(),
                out_path.display()
            );
            if let Some(error) = &run.error {
                eprintln!("{}: ended early: {error}", run.label);
            }
        }
    }
    Ok(())
}

/// Expands directories into their `*.txt` files (sorted).
fn scenario_files(paths: &[PathBuf]) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(path)
                .with_context(|| format!("cannot list {}", path.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")))
                .collect();
            found.sort();
            files.extend(found);
        } else {
            files.push(path.clone());
        }
    }
    Ok(files)
}
