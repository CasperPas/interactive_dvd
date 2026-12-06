//! Footer: the four stage bars with ETA and live frame rate, Start /
//! Cancel / Resume, the outcome of the last pack, and the pack log.

use std::time::Instant;

use eframe::egui;

use super::{error_text, warning_text};
use crate::app_state::{AppState, JobStatus, UiAction};
use crate::progress_model::{FooterStage, PackProgress, format_duration};

pub fn show(ui: &mut egui::Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let idle_progress = PackProgress::default();
    let (progress, cancelling) = match &state.job {
        JobStatus::Running {
            progress,
            cancelling,
        } => (progress, *cancelling),
        _ => (&idle_progress, false),
    };
    let finished = matches!(state.job, JobStatus::Finished(_));
    egui::Grid::new("stages")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for stage in FooterStage::ALL {
                let current = progress.stage() == Some(stage);
                let label = egui::RichText::new(stage.label());
                ui.label(if current { label.strong() } else { label });
                let f = if finished {
                    1.0
                } else {
                    progress.fraction(stage)
                };
                ui.add(
                    egui::ProgressBar::new(f as f32)
                        .desired_width(ui.available_width().min(520.0))
                        .show_percentage(),
                );
                ui.end_row();
            }
        });
    if let Some(stage) = progress.stage() {
        let mut line = stage.label().to_owned();
        if let Some(eta) = progress.eta(Instant::now()) {
            line.push_str(&format!(" · about {} left", format_duration(eta)));
        }
        if let Some(fps) = progress.fps() {
            line.push_str(&format!(" · {fps:.0} fps"));
        }
        if cancelling {
            line.push_str(" · cancelling…");
        }
        ui.label(line);
    }
    buttons(ui, state, actions);
    outcome(ui, state);
    egui::CollapsingHeader::new(format!("Log ({} lines)", state.log.len()))
        .id_salt("log")
        .default_open(false)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(160.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &state.log {
                        ui.monospace(line);
                    }
                });
        });
}

fn buttons(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<UiAction>) {
    ui.horizontal(|ui| {
        if state.is_running() {
            if ui.button("Cancel").clicked() {
                actions.push(UiAction::Cancel);
            }
            return;
        }
        let ready = state.job_to_start();
        let start = ui.add_enabled(ready.is_ok(), egui::Button::new("Start pack"));
        let start = match &ready {
            Err(why) => start.on_disabled_hover_text(why),
            Ok(_) => start,
        };
        if start.clicked() {
            actions.push(UiAction::Start);
        }
        let can_resume = state.last_job.is_some()
            && matches!(state.job, JobStatus::Cancelled | JobStatus::Failed(_));
        if can_resume
            && ui
                .button("Resume")
                .on_hover_text("Run the same pack again; finished work is reused")
                .clicked()
        {
            actions.push(UiAction::Resume);
        }
    });
    if state.last_job.is_none()
        && let Some(job) = &state.settings.interrupted
    {
        ui.horizontal_wrapped(|ui| {
            warning_text(
                ui,
                &format!(
                    "An earlier pack did not finish: {} to {}",
                    job.source.display(),
                    job.output.display()
                ),
            );
            if ui.button("Resume").clicked() {
                actions.push(UiAction::Resume);
            }
            if ui.button("Discard").clicked() {
                actions.push(UiAction::DiscardInterrupted);
            }
        });
    }
}

fn outcome(ui: &mut egui::Ui, state: &AppState) {
    match &state.job {
        JobStatus::Finished(s) => {
            ui.label(format!(
                "Packed {} ({:.1} MB, {}): {} cells, {} chapters, {} audio and {} subtitle tracks; \
                 {} segment(s) encoded, {} reused.",
                s.output.display(),
                s.size_bytes as f64 / 1e6,
                format_duration(std::time::Duration::from_secs_f64(s.duration_seconds)),
                s.cells,
                s.chapters,
                s.audio_tracks,
                s.subtitle_tracks,
                s.segments_encoded,
                s.segments_resumed
            ));
        }
        JobStatus::Failed(e) => error_text(ui, e),
        JobStatus::Cancelled => warning_text(
            ui,
            "Cancelled. Finished segments stay in the work folder; Resume continues from there.",
        ),
        JobStatus::Idle | JobStatus::Running { .. } => {}
    }
}
