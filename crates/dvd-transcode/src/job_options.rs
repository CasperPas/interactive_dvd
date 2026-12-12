//! Inputs and result of a [`PackJob`](crate::PackJob).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use dvd_core::manifest::StructureOptions;

use crate::encode_settings::{AudioSettings, VideoSettings};

/// Everything a pack needs.
#[derive(Debug, Clone, PartialEq)]
pub struct PackOptions {
    /// `VIDEO_TS` folder, a folder containing one, or an ISO or Nero NRG image.
    pub source: PathBuf,
    /// The `.mkv` to write.
    pub output: PathBuf,
    /// Work directory (extraction, encoded pieces, mux inputs); reused by a
    /// rerun to resume.
    pub work_dir: PathBuf,
    /// Keep the work directory after a successful pack. A cancelled or
    /// failed pack always keeps it, to resume from.
    pub keep_work_dir: bool,
    /// ffmpeg binary or its folder; `None` searches `PATH`.
    pub ffmpeg: Option<PathBuf>,
    pub video: VideoSettings,
    pub audio: AudioSettings,
    pub structure: StructureOptions,
    /// Tags of audio/subtitle tracks left out (`vts1t/audio/1`,
    /// `vts1t/subpicture/0`).
    pub exclude_tracks: BTreeSet<String>,
    /// Segments encoded at the same time (at least 1).
    pub jobs: usize,
}

/// Default work directory of an output: `<name>.work` beside the `.mkv`,
/// so a rerun for the same output resumes from it and packs of different
/// outputs never share one.
pub fn default_work_dir(output: &Path) -> PathBuf {
    let stem = output
        .file_stem()
        .map_or_else(|| "pack".into(), |s| s.to_string_lossy().into_owned());
    output.with_file_name(format!("{stem}.work"))
}

/// What a finished pack reports.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PackSummary {
    pub output: PathBuf,
    pub size_bytes: u64,
    /// Length of the output timeline, seconds.
    pub duration_seconds: f64,
    pub segments_encoded: usize,
    /// Segments taken from an earlier run.
    pub segments_resumed: usize,
    pub cells: usize,
    pub chapters: usize,
    pub audio_tracks: usize,
    pub subtitle_tracks: usize,
    /// Seconds and bytes of trailing silence added to audio tracks.
    pub padding_seconds: f64,
    pub padding_bytes: u64,
    /// Largest difference between an audio track's start offset at a
    /// segment join on the output and on the disc, milliseconds.
    pub max_join_drift_ms: f64,
    /// Read-back checks of the output, one line each.
    pub checks: Vec<String>,
}
