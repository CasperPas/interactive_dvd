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
    /// Print the structure of a DVD-Video source (VIDEO_TS folder or ISO image).
    Inspect {
        /// VIDEO_TS folder, a folder containing one, or an ISO 9660 image.
        path: PathBuf,
        /// Dump the full parsed structure as JSON instead of a tree.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Inspect { path, json } => commands::inspect::run(&path, json),
    }
}
