//! Video tab: encoder (only those the detected ffmpeg can use), quality
//! 18 to 32, speed preset, 10-bit, deinterlacing, optional upscale and
//! the number of parallel encodes.

use eframe::egui;

use dvd_transcode::{Deinterlace, VideoSettings};

use crate::app_state::AppState;

/// Quality range offered (CRF or constant quality; lower is better).
const QUALITY: std::ops::RangeInclusive<u8> = 18..=32;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let codecs = state.tools().map(|t| t.codecs.clone()).unwrap_or_default();
    let Some(video) = state.settings.video.as_mut() else {
        ui.weak("Video settings appear once ffmpeg has been checked.");
        return;
    };
    let before = video.clone();
    egui::Grid::new("video-settings")
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            ui.label("Encoder");
            egui::ComboBox::from_id_salt("codec")
                .selected_text(codec_label(video))
                .show_ui(ui, |ui| {
                    for c in &codecs {
                        let text = format!("{} ({})", c.name(), c.encoder());
                        if ui.selectable_label(video.codec == *c, text).clicked()
                            && video.codec != *c
                        {
                            video.codec = *c;
                            video.preset = c.default_preset().to_owned();
                        }
                    }
                });
            ui.end_row();
            ui.label("Quality");
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut video.quality, QUALITY));
                ui.weak("lower is better and larger");
            });
            ui.end_row();
            ui.label("Speed preset");
            if video.codec.speed_presets().is_empty() {
                ui.weak("not used by this encoder");
            } else {
                egui::ComboBox::from_id_salt("speed")
                    .selected_text(video.preset.clone())
                    .show_ui(ui, |ui| {
                        for p in video.codec.speed_presets() {
                            ui.selectable_value(&mut video.preset, (*p).to_owned(), *p);
                        }
                    });
            }
            ui.end_row();
            ui.label("10-bit");
            ui.checkbox(
                &mut video.ten_bit,
                "encode 10-bit (fewer banding artefacts)",
            );
            ui.end_row();
            ui.label("Deinterlace");
            ui.horizontal(|ui| {
                ui.radio_value(&mut video.deinterlace, Deinterlace::Off, "off");
                ui.radio_value(&mut video.deinterlace, Deinterlace::Yadif, "yadif");
                ui.radio_value(&mut video.deinterlace, Deinterlace::Bwdif, "bwdif");
            });
            ui.end_row();
            ui.label("Upscale");
            ui.checkbox(&mut video.upscale, "scale to 1080 lines with square pixels");
            ui.end_row();
        });
    if *video != before {
        state.settings.preset = None;
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label("Segments encoded at the same time");
        ui.add(egui::DragValue::new(&mut state.settings.jobs).range(1..=8));
    });
}

fn codec_label(v: &VideoSettings) -> String {
    format!("{} ({})", v.codec.name(), v.codec.encoder())
}

/// `hevc-nvenc q24 p5, 8-bit, bwdif`.
pub fn describe_video(v: &VideoSettings) -> String {
    let deinterlace = match v.deinterlace {
        Deinterlace::Off => "no deinterlace",
        Deinterlace::Yadif => "yadif",
        Deinterlace::Bwdif => "bwdif",
    };
    let speed = if v.preset.is_empty() {
        String::new()
    } else {
        format!(" speed {}", v.preset)
    };
    format!(
        "{} quality {}{}, {}, {}{}",
        v.codec.name(),
        v.quality,
        speed,
        if v.ten_bit { "10-bit" } else { "8-bit" },
        deinterlace,
        if v.upscale {
            ", upscaled to 1080 lines"
        } else {
            ""
        }
    )
}
