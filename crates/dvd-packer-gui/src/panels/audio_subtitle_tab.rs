//! Audio and Subtitles tab: what AC3/DTS/MPEG and LPCM audio become, the
//! re-encode bitrate, then per track whether it is included and (audio)
//! whether it is copied or re-encoded. Only codecs whose encoder the
//! detected ffmpeg has are offered.

use eframe::egui;

use dvd_transcode::encode_presets::audio_encoder;
use dvd_transcode::matroska_mux::TrackKind;
use dvd_transcode::{AudioCodec, FfmpegTools};

use crate::app_state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let tools = state.tools().map(|t| t.tools.clone());
    let available = |c: &AudioCodec| {
        audio_encoder(*c).is_none_or(|e| tools.as_ref().is_some_and(|t| has(t, e)))
    };
    let audio = &mut state.settings.audio;
    ui.heading("Audio formats");
    egui::Grid::new("audio-formats")
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            for (label, lpcm) in [("AC3, DTS and MPEG audio", false), ("LPCM audio", true)] {
                ui.label(label);
                let value = if lpcm {
                    &mut audio.lpcm
                } else {
                    &mut audio.compressed
                };
                ui.horizontal(|ui| {
                    for c in AudioCodec::allowed_for(lpcm)
                        .iter()
                        .filter(|c| available(c))
                    {
                        ui.radio_value(value, *c, codec_text(*c));
                    }
                });
                ui.end_row();
            }
            ui.label("Re-encode bitrate");
            ui.add(
                egui::DragValue::new(&mut audio.bitrate_kbps)
                    .range(64..=640)
                    .suffix(" kbit/s"),
            );
            ui.end_row();
        });
    ui.add_space(8.0);
    ui.heading("Tracks");
    let Some(disc) = state.loaded() else {
        ui.weak("Open a disc to choose its tracks.");
        return;
    };
    let tracks = disc.tracks.clone();
    if tracks.is_empty() {
        ui.weak("This disc lists no audio or subtitle streams.");
    }
    egui::Grid::new("tracks")
        .num_columns(3)
        .striped(true)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            ui.strong("Include");
            ui.strong("Track");
            ui.strong("Audio");
            ui.end_row();
            for t in tracks.iter() {
                let mut include = !state.exclude_tracks.contains(&t.tag);
                if ui.checkbox(&mut include, "").changed() {
                    if include {
                        state.exclude_tracks.remove(&t.tag);
                    } else {
                        state.exclude_tracks.insert(t.tag.clone());
                    }
                }
                ui.label(&t.label).on_hover_text(&t.tag);
                if t.kind == TrackKind::Audio {
                    let codecs = &mut state.settings.audio.track_codecs;
                    let default = if t.lpcm {
                        state.settings.audio.lpcm
                    } else {
                        state.settings.audio.compressed
                    };
                    let current = codecs.get(&t.tag).copied();
                    let shown = current.map_or_else(
                        || format!("as format ({})", codec_text(default)),
                        codec_text,
                    );
                    ui.add_enabled_ui(include, |ui| {
                        egui::ComboBox::from_id_salt(&t.tag)
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(current.is_none(), "as format")
                                    .clicked()
                                {
                                    codecs.remove(&t.tag);
                                }
                                for c in AudioCodec::allowed_for(t.lpcm)
                                    .iter()
                                    .filter(|c| available(c))
                                {
                                    if ui
                                        .selectable_label(current == Some(*c), codec_text(*c))
                                        .clicked()
                                    {
                                        codecs.insert(t.tag.clone(), *c);
                                    }
                                }
                            });
                    });
                } else {
                    ui.weak("VobSub, copied");
                }
                ui.end_row();
            }
        });
}

fn has(tools: &FfmpegTools, encoder: &str) -> bool {
    tools.encoders.contains(encoder)
}

fn codec_text(c: AudioCodec) -> String {
    match c {
        AudioCodec::Copy => "copy".to_owned(),
        AudioCodec::Flac => "FLAC".to_owned(),
        AudioCodec::Opus => "re-encode to Opus".to_owned(),
        AudioCodec::Aac => "re-encode to AAC".to_owned(),
    }
}
