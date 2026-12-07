//! `extract`: walk the VOBs of a DVD-Video source into a work directory
//! (segments, button sets, overlay images). The work itself lives in
//! [`dvd_transcode::extract`]; this command prints its events and, with
//! `--probe`, checks the segments with ffprobe.

use std::path::Path;
use std::time::Instant;

use anyhow::Context;
use dvd_transcode::extract::extract_work_dir;
use dvd_transcode::{CancelToken, EventSender, FfmpegTools, TranscodeError};

use super::event_printer::EventPrinter;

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
    let printer = EventPrinter::start();
    let events = EventSender::new(printer.sender());
    let result = extract_work_dir(
        source.as_ref(),
        &disc,
        opts.out,
        &events,
        &CancelToken::new(),
    );
    drop(events);
    printer.finish();
    let extraction = match result {
        Err(TranscodeError::Extraction(problems)) => {
            problems.iter().for_each(|p| println!("PROBLEM: {p}"));
            anyhow::bail!("{} consistency problems", problems.len());
        }
        other => other?,
    };
    if opts.probe {
        let tools = FfmpegTools::locate(None)?;
        // The probe runs ffprobe without a console, so Ctrl-C must reach it
        // through the cancel token, not through the console.
        let cancel = CancelToken::new();
        let on_ctrl_c = cancel.clone();
        ctrlc::set_handler(move || on_ctrl_c.cancel()).context("installing the Ctrl-C handler")?;
        let segments = opts.out.join("segments");
        let outliers = super::extract_probe::probe_segments(
            &tools,
            &segments,
            &extraction.report.records,
            &cancel,
        )?;
        println!("ffprobe outliers: {outliers}");
    }
    println!(
        "extract finished in {:.1} s",
        started.elapsed().as_secs_f64()
    );
    Ok(())
}
