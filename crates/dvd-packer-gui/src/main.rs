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

fn main() -> anyhow::Result<()> {
    let automation = script_from_args()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("InterDVD Packer")
            .with_inner_size([1100.0, 780.0])
            .with_min_inner_size([760.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "InterDVD Packer",
        options,
        Box::new(move |cc| Ok(Box::new(PackerApp::new(&cc.egui_ctx, automation)))),
    )
    .map_err(|e| anyhow::anyhow!("cannot open the window: {e}"))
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
