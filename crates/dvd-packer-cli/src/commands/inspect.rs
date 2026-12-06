//! `inspect`: parse a DVD-Video source and print its structure.
//!
//! Without flags a readable tree is printed (titles, chapters, PGCs, cells,
//! streams, menus). With `--json` the whole parsed [`Disc`] is written as
//! pretty-printed JSON, which is also the format used to compare two parses.

use std::io::Write;
use std::path::Path;

use anyhow::Context;
use dvd_parser::Disc;

use super::inspect_tree::write_tree;

/// Runs the `inspect` subcommand.
pub fn run(path: &Path, json: bool) -> anyhow::Result<()> {
    let disc = dvd_parser::open_and_parse(path)
        .with_context(|| format!("cannot read DVD-Video source {}", path.display()))?;
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    if json {
        write_json(&mut out, &disc)?;
    } else {
        write_tree(&mut out, &disc)?;
    }
    out.flush()?;
    Ok(())
}

fn write_json(out: &mut impl Write, disc: &Disc) -> anyhow::Result<()> {
    serde_json::to_writer_pretty(&mut *out, disc)?;
    writeln!(out)?;
    Ok(())
}
