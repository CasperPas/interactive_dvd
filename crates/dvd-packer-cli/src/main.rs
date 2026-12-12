//! `dvd-packer-cli`: headless front end of the InterDVD packer.

mod commands;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// Command-line interface of the InterDVD packer.
#[derive(Debug, Parser)]
#[command(name = "dvd-packer-cli", version, about = "InterDVD packer (headless)")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print the structure of a DVD-Video source (VIDEO_TS folder, ISO image or Nero NRG image).
    Inspect {
        /// VIDEO_TS folder, a folder containing one, or an ISO 9660 or Nero NRG image.
        path: PathBuf,
        /// Dump the full parsed structure as JSON instead of a tree.
        #[arg(long)]
        json: bool,
    },
    /// Walk the VOBs into a work directory: segment program streams, button
    /// sets, overlay images and VobSub pairs (resumes a previous run).
    Extract {
        /// VIDEO_TS folder, a folder containing one, or an ISO 9660 or Nero NRG image.
        source: PathBuf,
        /// Work directory to fill.
        #[arg(long, default_value = "work")]
        out: PathBuf,
        /// Check every segment with ffprobe (the bundled one, else PATH).
        #[arg(long)]
        probe: bool,
    },
    /// Pack a DVD-Video source into one interactive Matroska file: encode,
    /// measure, build the manifest, mux and verify (resumes a previous run
    /// in the same work directory; Ctrl-C cancels).
    Pack(Box<commands::pack_args::PackArgs>),
    /// Run scenario scripts through the navigation VM and write JSONL traces.
    Trace {
        /// VIDEO_TS folder, a folder containing one, or an ISO 9660 or Nero NRG image.
        source: PathBuf,
        /// Scenario files, or directories of `*.txt` scenarios.
        #[arg(required = true)]
        scenarios: Vec<PathBuf>,
        /// Output directory; each run writes `<label>.jsonl` there.
        #[arg(long, default_value = "traces")]
        out: PathBuf,
        /// Seed of the VM's random generator (random/shuffle PGCs, `rnd`).
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Add GPRM 0..15 to every line (not part of oracle diffs).
        #[arg(long)]
        registers: bool,
    },
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Inspect { path, json } => commands::inspect::run(&path, json),
        Command::Extract { source, out, probe } => {
            commands::extract::run(&commands::extract::ExtractOptions {
                source: &source,
                out: &out,
                probe,
            })
        }
        Command::Pack(args) => commands::pack::run(&args),
        Command::Trace {
            source,
            scenarios,
            out,
            seed,
            registers,
        } => commands::trace::run(&commands::trace::TraceOptions {
            source: &source,
            scenarios: &scenarios,
            out_dir: &out,
            seed,
            registers,
        }),
    }
}
