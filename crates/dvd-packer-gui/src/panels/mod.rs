//! Window layout (after HandBrake): source and output on top, the ffmpeg
//! status row and tab strip below them, the selected tab in the middle,
//! and the progress footer at the bottom.

mod audio_subtitle_tab;
mod ffmpeg_status;
mod progress_footer;
mod source_bar;
mod structure_tab;
mod summary_tab;
mod video_tab;

use eframe::egui;

use crate::app_state::{AppState, Tab, UiAction};

const TABS: [(Tab, &str); 4] = [
    (Tab::Summary, "Summary / Presets"),
    (Tab::Video, "Video"),
    (Tab::AudioSubtitles, "Audio and Subtitles"),
    (Tab::Structure, "Structure"),
];

/// Draws the whole window; actions needing the worker go to `actions`.
pub fn draw(ui: &mut egui::Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    egui::Panel::top("source").show(ui, |ui| {
        ui.add_space(4.0);
        source_bar::show(ui, state, actions);
        ui.separator();
        ffmpeg_status::show(ui, state, actions);
        ui.separator();
        ui.horizontal(|ui| {
            for (tab, label) in TABS {
                ui.selectable_value(&mut state.tab, tab, label);
            }
        });
        ui.add_space(2.0);
    });
    egui::Panel::bottom("progress")
        .resizable(true)
        .show(ui, |ui| {
            ui.add_space(4.0);
            progress_footer::show(ui, state, actions);
            ui.add_space(4.0);
        });
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Settings stay fixed while a pack runs.
                let running = state.is_running();
                ui.add_enabled_ui(!running, |ui| match state.tab {
                    Tab::Summary => summary_tab::show(ui, state),
                    Tab::Video => video_tab::show(ui, state),
                    Tab::AudioSubtitles => audio_subtitle_tab::show(ui, state),
                    Tab::Structure => structure_tab::show(ui, state, actions),
                });
            });
    });
}

/// Red text for errors.
fn error_text(ui: &mut egui::Ui, text: &str) {
    ui.colored_label(ui.visuals().error_fg_color, text);
}

/// Amber text for warnings.
fn warning_text(ui: &mut egui::Ui, text: &str) {
    ui.colored_label(ui.visuals().warn_fg_color, text);
}
