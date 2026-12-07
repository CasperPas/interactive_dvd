//! ffmpeg status row: the detected binary, its version and usable video
//! encoders, or the problem with a picker for the binary.

use dvd_transcode::ToolSource;
use eframe::egui;

use super::error_text;
use crate::app_state::{AppState, ToolsStatus, UiAction};

/// Words for where the ffmpeg in use came from, shown after its path.
fn source_text(source: ToolSource) -> &'static str {
    match source {
        ToolSource::Chosen => "chosen by you",
        ToolSource::Bundled => "included",
        ToolSource::System => "from PATH",
    }
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let idle = !state.is_running();
    ui.horizontal_wrapped(|ui| {
        ui.strong("ffmpeg")
            .on_hover_text("Uses FFmpeg under the LGPL 2.1");
        match &state.tools {
            ToolsStatus::Probing => {
                ui.spinner();
                ui.label("Checking ffmpeg and its encoders…");
            }
            ToolsStatus::Ready(info) => {
                ui.label(format!(
                    "{} at {} ({})",
                    info.tools.version,
                    info.tools.ffmpeg.display(),
                    source_text(info.tools.source)
                ));
                let names: Vec<&str> = info.codecs.iter().map(|c| c.name()).collect();
                ui.weak(format!("video encoders: {}", names.join(", ")));
            }
            ToolsStatus::Failed(e) => error_text(ui, e),
        }
    });
    ui.horizontal(|ui| {
        let probing = matches!(state.tools, ToolsStatus::Probing);
        let enabled = idle && !probing;
        if ui
            .add_enabled(enabled, egui::Button::new("Choose ffmpeg…"))
            .on_hover_text("The ffmpeg program, or the folder holding ffmpeg and ffprobe")
            .clicked()
        {
            let mut dialog = rfd::FileDialog::new();
            if cfg!(windows) {
                dialog = dialog.add_filter("ffmpeg", &["exe"]);
            }
            if let Some(path) = dialog.pick_file() {
                actions.push(UiAction::UseFfmpeg(Some(path)));
            }
        }
        let custom = state.settings.ffmpeg.is_some();
        if ui
            .add_enabled(enabled && custom, egui::Button::new("Use included ffmpeg"))
            .on_hover_text("Forget the chosen ffmpeg and use the included one, or the one on PATH")
            .clicked()
        {
            actions.push(UiAction::UseFfmpeg(None));
        }
        let label = if matches!(state.tools, ToolsStatus::Failed(_)) {
            "Check again"
        } else {
            "Detect again"
        };
        if ui
            .add_enabled(enabled, egui::Button::new(label))
            .on_hover_text("Look for ffmpeg again and test every video encoder")
            .clicked()
        {
            actions.push(UiAction::UseFfmpeg(state.settings.ffmpeg.clone()));
        }
    });
}
