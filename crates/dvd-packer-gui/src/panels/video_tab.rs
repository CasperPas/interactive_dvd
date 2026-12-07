//! Video tab: encoder (hardware and software groups, only those that passed
//! their probe), quality, speed preset, 10-bit, deinterlacing, optional
//! upscale, the advanced options of the encoder and the number of parallel
//! encodes. Encoders that did not pass are listed below with the reason.

use eframe::egui;

use dvd_transcode::{Deinterlace, VideoCodec, VideoSettings};
use dvd_ui_theme::spacing;

use crate::advanced_choices::take_codec;
use crate::app_state::{AppState, UiAction};
use crate::panels::advanced_video::{self, AdvancedRequest};

pub fn show(ui: &mut egui::Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let Some(info) = state.tools() else {
        ui.weak("Video settings appear once ffmpeg has been checked.");
        return;
    };
    let codecs = info.codecs.clone();
    let unavailable = info.unavailable.clone();
    let ten_bit_ok: Vec<VideoCodec> = codecs
        .iter()
        .copied()
        .filter(|c| info.tools.ten_bit_usable(*c))
        .collect();
    let Some(selected) = state.settings.video.as_ref().map(|v| v.codec) else {
        ui.weak("Video settings appear once ffmpeg has been checked.");
        return;
    };
    let ten_bit_reason = info
        .tools
        .encoder_probe(selected)
        .and_then(|p| p.ten_bit.reason().map(str::to_owned))
        .unwrap_or_else(|| "this encoder has no 10-bit output".to_owned());
    let open = state.advanced_open.take();
    let Some(video) = state.settings.video.as_mut() else {
        return;
    };
    let before = video.clone();
    let spec = video.codec.spec();
    let (extra_text, stash) = (&mut state.advanced_extra, &mut state.advanced_stash);
    egui::Grid::new("video-settings")
        .num_columns(2)
        .spacing([spacing::L, spacing::S])
        .show(ui, |ui| {
            ui.label("Encoder");
            egui::ComboBox::from_id_salt("codec")
                .selected_text(spec.label)
                .show_ui(ui, |ui| {
                    for (heading, hardware) in [("Hardware", true), ("Software", false)] {
                        ui.weak(heading);
                        for c in codecs.iter().filter(|c| c.is_hardware() == hardware) {
                            let selected = video.codec == *c;
                            if ui.selectable_label(selected, c.spec().label).clicked() && !selected
                            {
                                take_codec(video, *c, &ten_bit_ok, extra_text, stash);
                            }
                        }
                    }
                });
            ui.end_row();
            ui.label("Quality");
            ui.horizontal(|ui| match spec.quality {
                Some(q) => {
                    ui.add(egui::Slider::new(&mut video.quality, q.min..=q.max));
                    ui.weak("lower is better and larger");
                }
                None => {
                    ui.weak("not used by this encoder (lossless)");
                }
            });
            ui.end_row();
            ui.label("Speed preset");
            if spec.speed_presets.is_empty() {
                ui.weak("not used by this encoder");
            } else {
                egui::ComboBox::from_id_salt("speed")
                    .selected_text(video.preset.clone())
                    .show_ui(ui, |ui| {
                        for p in spec.speed_presets {
                            ui.selectable_value(&mut video.preset, (*p).to_owned(), *p);
                        }
                    });
            }
            ui.end_row();
            ui.label("10-bit");
            let ten_ok = ten_bit_ok.contains(&video.codec);
            ui.add_enabled_ui(ten_ok, |ui| {
                ui.checkbox(
                    &mut video.ten_bit,
                    "encode 10-bit (fewer banding artefacts)",
                )
                .on_disabled_hover_text(format!("Not available here: {ten_bit_reason}"));
            });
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
    ui.add_space(spacing::S);
    let request = advanced_video::show(ui, video, extra_text, &state.settings_test, open);
    if request == Some(AdvancedRequest::TestSettings) {
        actions.push(UiAction::TestSettings);
    }
    if *video != before {
        state.settings.preset = None;
    }
    ui.add_space(spacing::S);
    ui.horizontal(|ui| {
        ui.label("Segments encoded at the same time");
        ui.add(egui::DragValue::new(&mut state.settings.jobs).range(1..=8));
    });
    ui.add_space(spacing::M);
    egui::CollapsingHeader::new(format!("Not available here ({})", unavailable.len()))
        .default_open(false)
        .show(ui, |ui| {
            for (codec, why) in &unavailable {
                ui.weak(format!("{}: {why}", codec.spec().label));
            }
        });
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
