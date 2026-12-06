//! Summary/Presets tab: the presets usable with the detected ffmpeg, the
//! settings that will be used, and the disc's titles.

use eframe::egui;

use super::warning_text;
use crate::app_state::AppState;
use crate::panels::video_tab::describe_video;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    if let Some(note) = &state.notice {
        warning_text(ui, note);
    }
    ui.heading("Presets");
    let presets = state.tools().map(|t| t.presets.clone()).unwrap_or_default();
    if presets.is_empty() {
        ui.weak("Presets appear once ffmpeg has been checked.");
    }
    for (preset, settings) in presets {
        ui.horizontal(|ui| {
            let selected = state.settings.preset.as_deref() == Some(preset.name());
            let button = egui::Button::selectable(selected, preset.label());
            match settings {
                Some((video, _)) => {
                    if ui.add(button).clicked() {
                        state.select_preset(preset.name());
                    }
                    ui.weak(describe_video(&video));
                }
                None => {
                    ui.add_enabled(false, button);
                    ui.weak("not available: this ffmpeg cannot use its encoder");
                }
            }
        });
    }
    ui.add_space(8.0);
    ui.heading("Settings for this pack");
    egui::Grid::new("summary-settings")
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            let preset = state.settings.preset.as_deref().unwrap_or("custom");
            ui.label("Preset");
            ui.label(preset);
            ui.end_row();
            ui.label("Video");
            ui.label(
                state
                    .settings
                    .video
                    .as_ref()
                    .map_or_else(|| "not chosen yet".to_owned(), describe_video),
            );
            ui.end_row();
            let a = &state.settings.audio;
            ui.label("Audio");
            ui.label(format!(
                "AC3/DTS/MPEG {}, LPCM {}, {} kbit/s re-encodes, {} per-track change(s)",
                a.compressed.name(),
                a.lpcm.name(),
                a.bitrate_kbps,
                a.track_codecs.len()
            ));
            ui.end_row();
            ui.label("Tracks left out");
            ui.label(state.exclude_tracks.len().to_string());
            ui.end_row();
            let s = &state.structure;
            ui.label("Structure");
            ui.label(format!(
                "{} title(s) and {} PGC(s) skipped, first play {}",
                s.skip_titles.len(),
                s.skip_pgcs.len(),
                if s.first_play.is_some() {
                    "retargeted"
                } else {
                    "as on the disc"
                }
            ));
            ui.end_row();
            ui.label("Parallel encodes");
            ui.label(state.settings.jobs.to_string());
            ui.end_row();
        });
    ui.add_space(8.0);
    ui.heading("Disc");
    match state.loaded() {
        Some(d) => {
            if let Some(titles) = d.tree.first() {
                for row in &titles.rows {
                    ui.label(&row.label);
                }
            }
            for w in &d.disc.warnings {
                warning_text(ui, &format!("warning: {w}"));
            }
        }
        None => {
            ui.weak("Open a disc to see its titles.");
        }
    }
}
