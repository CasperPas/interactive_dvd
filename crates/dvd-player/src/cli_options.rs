//! Command-line options of `dvd-player`.

use std::path::PathBuf;

use clap::Parser;

use crate::dvd::seek_guard::SeekScope;
use crate::ui::backdrop_blur::BackdropMode;

/// Plays interactive DVD Matroska files with their menus, and any other
/// media file plainly.
#[derive(Debug, Clone, Parser)]
#[command(name = "dvd-player", version)]
pub struct CliOptions {
    /// Media file to open (or drop one on the window, or press O).
    pub file: Option<PathBuf>,

    /// libmpv shared library to load (default: IDVD_LIBMPV, then next to
    /// the executable, then the repository's third_party/libmpv/).
    #[arg(long)]
    pub libmpv: Option<PathBuf>,

    /// Play as an ordinary file even if it carries DVD navigation.
    #[arg(long)]
    pub plain: bool,

    /// Scenario scripts (files, or folders of *.txt) to run against the
    /// live player, in order; see `dvd_player::script` for the steps.
    #[arg(long = "script")]
    pub scripts: Vec<PathBuf>,

    /// Write live navigation traces to `<DIR>/<label>.jsonl` while scripts run.
    #[arg(long)]
    pub trace: Option<PathBuf>,

    /// Folder for script captures and cell-end screenshots.
    #[arg(long)]
    pub capture_dir: Option<PathBuf>,

    /// Screenshot the decoded video at every cell end into --capture-dir.
    #[arg(long)]
    pub capture_cell_ends: bool,

    /// Seed for random/shuffle PGCs and the random set operation.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,

    /// Close the window when the scripts are done.
    #[arg(long)]
    pub exit_after_script: bool,

    /// Start without the on-screen controls (H toggles them).
    #[arg(long)]
    pub no_hud: bool,

    /// Start muted (this run only; the remembered mute is kept).
    #[arg(long)]
    pub mute: bool,

    /// Use the system's window frame instead of the borderless one.
    #[arg(long)]
    pub native_frame: bool,

    /// Backdrop of the on-screen controls: blurred video, a flat
    /// translucent fill, or blur with an automatic fallback to flat when
    /// its measured GPU time is too high. On macOS, where GPU time cannot be
    /// measured, `auto` keeps the blur.
    #[arg(long, value_enum, default_value_t = BackdropMode::Auto)]
    pub backdrop: BackdropMode,

    /// Range user seeks cover in an interactive file: `pgc` (the whole
    /// title) or `program` (only the current chapter). Default: the
    /// remembered setting (`pgc`); the HUD button or C toggles it while
    /// watching, and the choice is remembered.
    #[arg(long, value_enum)]
    pub seek_scope: Option<SeekScope>,
}
