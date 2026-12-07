//! Window layout (after HandBrake): source and output on top, the ffmpeg
//! status row and tab strip below them, the selected tab in the middle,
//! and the progress footer at the bottom.

mod advanced_video;
mod audio_subtitle_tab;
mod ffmpeg_status;
mod progress_footer;
mod source_bar;
mod structure_tab;
mod summary_tab;
mod video_tab;

use dvd_ui_theme::{colour, spacing};
use eframe::egui::{self, Margin, RichText};

use crate::app_state::{AppState, Tab, UiAction};

const TABS: [(Tab, &str); 4] = [
    (Tab::Summary, "Summary / Presets"),
    (Tab::Video, "Video"),
    (Tab::AudioSubtitles, "Audio and Subtitles"),
    (Tab::Structure, "Structure"),
];

/// Draws the whole window; actions needing the worker go to `actions`.
pub fn draw(ui: &mut egui::Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    // Raised panels (source, progress) frame the darker work area.
    let panel = |fill| {
        egui::Frame::new()
            .fill(fill)
            .inner_margin(Margin::symmetric(spacing::L as i8, spacing::M as i8))
    };
    egui::Panel::top("source")
        .frame(panel(colour::SURFACE).stroke(egui::Stroke::new(1.0, colour::BORDER)))
        .show(ui, |ui| {
            source_bar::show(ui, state, actions);
            ui.add_space(spacing::XS);
            ffmpeg_status::show(ui, state, actions);
            ui.add_space(spacing::S);
            tab_strip(ui, state);
        });
    egui::Panel::bottom("progress")
        .resizable(true)
        .frame(panel(colour::SURFACE).stroke(egui::Stroke::new(1.0, colour::BORDER)))
        .show(ui, |ui| {
            progress_footer::show(ui, state, actions);
        });
    egui::CentralPanel::default()
        .frame(panel(colour::BACKGROUND))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Settings stay fixed while a pack runs.
                    let running = state.is_running();
                    ui.add_enabled_ui(!running, |ui| match state.tab {
                        Tab::Summary => summary_tab::show(ui, state),
                        Tab::Video => video_tab::show(ui, state, actions),
                        Tab::AudioSubtitles => audio_subtitle_tab::show(ui, state),
                        Tab::Structure => structure_tab::show(ui, state, actions),
                    });
                });
        });
}

/// The tabs as a segmented row: the selected one filled with the accent.
fn tab_strip(ui: &mut egui::Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = spacing::XS;
        for (tab, label) in TABS {
            let selected = state.tab == tab;
            let text = RichText::new(label).color(if selected {
                colour::TEXT
            } else {
                colour::TEXT_MUTED
            });
            let fill = if selected {
                colour::ACCENT_PRESSED
            } else {
                colour::SURFACE_RAISED
            };
            if ui.add(egui::Button::new(text).fill(fill)).clicked() {
                state.tab = tab;
            }
        }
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
