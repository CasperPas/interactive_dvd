//! `dvd-packer-gui`: opens the packer window.
//!
//! Development option: `--script <file>` runs a script of window actions
//! (see `automation_script`) for checks without a person at the screen.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Context;
use dvd_packer_gui::app::PackerApp;
use dvd_packer_gui::automation::Automation;
use dvd_packer_gui::automation_script::parse_script;
use eframe::egui;
use std::sync::Arc;

fn main() -> anyhow::Result<()> {
    let automation = script_from_args()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("InterDVD Packer")
            .with_inner_size([1100.0, 780.0])
            .with_min_inner_size([760.0, 560.0])
            .with_drag_and_drop(true)
            .with_app_id("dvd-packer-gui")
            .with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "InterDVD Packer",
        options,
        Box::new(move |cc| Ok(Box::new(PackerApp::new(&cc.egui_ctx, automation)))),
    )
    .map_err(|e| anyhow::anyhow!("cannot open the window: {e}"))
}

/// The window and taskbar icon. On macOS an empty icon: eframe would replace the
/// app bundle's icon in the Dock with its own default, so the bundle's icon stays.
fn window_icon() -> Arc<egui::IconData> {
    if cfg!(target_os = "macos") {
        return Arc::new(egui::IconData::default());
    }
    Arc::new(
        eframe::icon_data::from_png_bytes(include_bytes!(
            "../../../packaging/icons/dvd-packer.png"
        ))
        .expect("the packaged packer icon is a PNG"),
    )
}

/// `--script <file>` from the command line, parsed.
fn script_from_args() -> anyhow::Result<Option<Automation>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => Ok(None),
        [flag, path] if flag == "--script" => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("cannot read script {path}"))?;
            let steps = parse_script(&text).map_err(anyhow::Error::msg)?;
            Ok(Some(Automation::new(steps)))
        }
        _ => anyhow::bail!("usage: dvd-packer-gui [--script <file>]"),
    }
}
