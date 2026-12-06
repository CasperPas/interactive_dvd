//! Minimal on-screen controls: open, play/pause, a seek bar, the time and
//! a status line (for interactive files: PGC, program, cell, cell time).
//! A placeholder until the final on-screen controller replaces it.

use eframe::egui::{self, Panel, Slider, Ui};

use crate::input::PlayerCommand;

/// What the HUD shows.
#[derive(Debug, Clone, Default)]
pub struct HudModel {
    pub title: String,
    pub paused: bool,
    /// `(position, length)` in seconds of the seekable range (whole file,
    /// or the current PGC of an interactive file).
    pub position: Option<(f64, f64)>,
    /// Seeking allowed now (refused, for example, while buttons are shown).
    pub seekable: bool,
    /// Debug line for interactive files.
    pub status: Option<String>,
    pub notice: Option<String>,
}

/// `h:mm:ss`.
pub fn format_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Draws the HUD at the bottom of `ui`; returns the commands clicked.
pub fn show(ui: &mut Ui, model: &HudModel) -> Vec<PlayerCommand> {
    let mut commands = Vec::new();
    Panel::bottom("minimal_hud").show(ui, |ui| {
        if let Some(notice) = &model.notice {
            ui.colored_label(egui::Color32::YELLOW, notice);
        }
        if let Some(status) = &model.status {
            ui.monospace(status);
        }
        ui.horizontal(|ui| {
            if ui.button("Open").clicked() {
                commands.push(PlayerCommand::Open);
            }
            let label = if model.paused { "Play" } else { "Pause" };
            if ui.button(label).clicked() {
                commands.push(PlayerCommand::TogglePause);
            }
            let (mut pos, len) = model.position.unwrap_or((0.0, 0.0));
            ui.label(format!("{} / {}", format_time(pos), format_time(len)));
            ui.style_mut().spacing.slider_width = (ui.available_width() - 16.0).max(40.0);
            let slider = Slider::new(&mut pos, 0.0..=len.max(0.001)).show_value(false);
            let response = ui.add_enabled(model.seekable && len > 0.0, slider);
            if response.drag_stopped() || (response.changed() && !response.dragged()) {
                commands.push(PlayerCommand::SeekTo(pos));
            }
        });
        ui.small(&model.title);
    });
    commands
}
