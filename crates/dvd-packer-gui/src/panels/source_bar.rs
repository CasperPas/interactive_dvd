//! Top bar: open a `VIDEO_TS` folder or ISO/NRG image (native dialog or drag and
//! drop), the disc summary badge, and the output file.

use eframe::egui;

use super::error_text;
use crate::app_state::{AppState, DiscStatus, UiAction};
use crate::settings_mapping::work_dir_for;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let idle = !state.is_running();
    ui.horizontal(|ui| {
        ui.strong("Source");
        if ui
            .add_enabled(idle, egui::Button::new("Open VIDEO_TS folder…"))
            .clicked()
            && let Some(dir) = start_dir(state).pick_folder()
        {
            actions.push(UiAction::OpenSource(dir));
        }
        if ui
            .add_enabled(idle, egui::Button::new("Open disc image…"))
            .clicked()
            && let Some(file) = start_dir(state)
                .add_filter("ISO or NRG image", &["iso", "ISO", "nrg", "NRG"])
                .pick_file()
        {
            actions.push(UiAction::OpenSource(file));
        }
        match &state.source {
            Some(p) => ui.monospace(p.display().to_string()),
            None => ui.weak("or drop a VIDEO_TS folder or an ISO or NRG image on this window"),
        };
    });
    ui.horizontal_wrapped(|ui| match &state.disc {
        DiscStatus::Empty => {
            ui.weak("No disc open.");
        }
        DiscStatus::Loading => {
            ui.spinner();
            ui.label("Reading the disc…");
        }
        DiscStatus::Loaded(d) => {
            ui.label(egui::RichText::new(&d.badge.name).strong().size(15.0));
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(d.badge.line());
            });
        }
        DiscStatus::Failed(e) => error_text(ui, e),
    });
    ui.horizontal_wrapped(|ui| {
        ui.strong("Output");
        let enabled = idle && state.loaded().is_some();
        if ui
            .add_enabled(enabled, egui::Button::new("Save as…"))
            .clicked()
        {
            let mut dialog = rfd::FileDialog::new().add_filter("Matroska", &["mkv"]);
            if let Some(out) = &state.output {
                if let Some(dir) = out.parent() {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(name) = out.file_name() {
                    dialog = dialog.set_file_name(name.to_string_lossy());
                }
            }
            if let Some(mut path) = dialog.save_file() {
                if path.extension().is_none() {
                    path.set_extension("mkv");
                }
                state.settings.output_dir = path.parent().map(Into::into);
                state.output = Some(path);
                state.output_is_default = false;
            }
        }
        match &state.output {
            Some(out) => {
                ui.monospace(out.display().to_string());
                ui.weak(format!("work folder: {}", work_dir_for(out).display()));
            }
            None => {
                ui.weak("chosen after the disc is read");
            }
        }
    });
}

/// A dialog starting in the folder of the last source.
fn start_dir(state: &AppState) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new();
    match state.settings.last_source.as_ref().and_then(|p| p.parent()) {
        Some(dir) => dialog.set_directory(dir),
        None => dialog,
    }
}
