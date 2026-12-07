//! `dvd-player`: plays interactive DVD Matroska files with their menus and
//! any other media file plainly. See `dvd-player --help`.
//!
//! Release builds on Windows are window applications (no console opens on
//! double click); the log still reaches stderr when it is redirected, and a
//! start-up error is also shown in a message box on every platform, since a
//! program started from Finder or a double click has no terminal to show it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, anyhow};
use clap::Parser;
use dvd_mpv_sys::MpvLibrary;
use dvd_player::app::PlayerApp;
use dvd_player::cli_options::CliOptions;
use dvd_player::mpv::libmpv_locator;
use dvd_player::script::load_scripts;
use dvd_player::ui::window_chrome::ChromeStyle;
use dvd_player::{player_log, plog};
use eframe::egui;

fn main() -> anyhow::Result<()> {
    let result = run();
    if let Err(e) = &result
        && !cfg!(debug_assertions)
    {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("InterDVD Player")
            .set_description(format!("{e:#}"))
            .show();
    }
    result
}

fn run() -> anyhow::Result<()> {
    player_log::init();
    let cli = CliOptions::try_parse().unwrap_or_else(|e| {
        // Windows release builds have no console, so help and usage text
        // go to a dialog there; elsewhere it prints to the terminal.
        if cfg!(windows) && !cfg!(debug_assertions) {
            rfd::MessageDialog::new()
                .set_title("InterDVD Player")
                .set_description(e.to_string())
                .show();
        }
        e.exit()
    });
    let scripts = load_scripts(&cli.scripts).map_err(|e| anyhow!(e))?;
    for dir in [&cli.trace, &cli.capture_dir].into_iter().flatten() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let lib_path = libmpv_locator::locate(cli.libmpv.as_deref()).map_err(|tried| {
        let list: Vec<String> = tried.iter().map(|p| p.display().to_string()).collect();
        anyhow!(
            "libmpv ({}) not found; tried: {}. Put it next to the program, {} or pass --libmpv.",
            libmpv_locator::LIBMPV_FILE,
            list.join(", "),
            libmpv_locator::BUILD_HINT
        )
    })?;
    let lib = MpvLibrary::load(&lib_path)?;
    let (major, minor) = lib.api_version();
    plog!(
        "libmpv",
        "loaded {} (client API {major}.{minor})",
        lib_path.display()
    );

    let chrome = ChromeStyle::for_platform(cli.native_frame);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: chrome.viewport(
            egui::ViewportBuilder::default()
                .with_title("InterDVD Player")
                .with_inner_size([960.0, 600.0])
                .with_min_inner_size([480.0, 300.0])
                .with_drag_and_drop(true),
        ),
        ..Default::default()
    };
    eframe::run_native(
        "InterDVD Player",
        options,
        Box::new(move |cc| Ok(Box::new(PlayerApp::new(cc, lib, cli, scripts)?))),
    )
    .map_err(|e| anyhow!("window: {e}"))
}
