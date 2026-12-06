//! `dvd-player`: plays interactive DVD Matroska files with their menus and
//! any other media file plainly. See `dvd-player --help`.

use anyhow::{Context, anyhow};
use clap::Parser;
use dvd_mpv_sys::MpvLibrary;
use dvd_player::app::PlayerApp;
use dvd_player::cli_options::CliOptions;
use dvd_player::mpv::libmpv_locator;
use dvd_player::script::load_scripts;
use dvd_player::{player_log, plog};
use eframe::egui;

fn main() -> anyhow::Result<()> {
    player_log::init();
    let cli = CliOptions::parse();
    let scripts = load_scripts(&cli.scripts).map_err(|e| anyhow!(e))?;
    for dir in [&cli.trace, &cli.capture_dir].into_iter().flatten() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let lib_path = libmpv_locator::locate(cli.libmpv.as_deref()).map_err(|tried| {
        let list: Vec<String> = tried.iter().map(|p| p.display().to_string()).collect();
        anyhow!(
            "libmpv ({}) not found; tried: {}. Run tools/fetch-libmpv.ps1 or pass --libmpv.",
            libmpv_locator::LIBMPV_FILE,
            list.join(", ")
        )
    })?;
    let lib = MpvLibrary::load(&lib_path)?;
    let (major, minor) = lib.api_version();
    plog!(
        "libmpv",
        "loaded {} (client API {major}.{minor})",
        lib_path.display()
    );

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("InterDVD Player")
            .with_inner_size([960.0, 600.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "InterDVD Player",
        options,
        Box::new(move |cc| Ok(Box::new(PlayerApp::new(cc, lib, cli, scripts)?))),
    )
    .map_err(|e| anyhow!("window: {e}"))
}
