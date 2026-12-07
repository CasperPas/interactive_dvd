//! The Advanced section of the Video tab: rate control, keyframes, the
//! encoder's own options, the Extra options box and "Test settings". Drawing
//! only; the choices live in [`crate::advanced_choices`].

use dvd_transcode::VideoSettings;
use dvd_transcode::encoder_option_spec::{OptionKind, OptionSpec};
use dvd_transcode::encoder_option_table::options_of;
use dvd_ui_theme::{colour, spacing};
use eframe::egui;

use crate::advanced_choices::{TestState, extra_problems, reset, set_bitrate_mode, set_extra_text};

/// Average bitrate when the rate control is switched to it (kbit/s).
const DEFAULT_BITRATE_KBPS: &str = "4000";

/// What the section asks the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvancedRequest {
    TestSettings,
}

/// Draws the section for `video`. `extra_text` is the Extra options box's
/// text; `open` forces the section open or closed for one frame.
pub fn show(
    ui: &mut egui::Ui,
    video: &mut VideoSettings,
    extra_text: &mut String,
    test: &TestState,
    open: Option<bool>,
) -> Option<AdvancedRequest> {
    let title = format!("Advanced ({} changed)", video.advanced.len());
    let mut request = None;
    // The title changes with the option count; the id must not, or the section closes on each change.
    egui::CollapsingHeader::new(title)
        .id_salt("advanced-section")
        .default_open(false)
        .open(open)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Reset to defaults").clicked() {
                    reset(video, extra_text);
                }
            });
            let options = options_of(video.codec);
            if options.is_empty() && video.codec.spec().quality.is_none() {
                ui.weak("This encoder has no advanced options.");
            }
            egui::Grid::new("advanced-options")
                .num_columns(2)
                .spacing([spacing::L, spacing::S])
                .show(ui, |ui| {
                    if options.iter().any(|o| o.id == "bitrate") {
                        rate_control(ui, video);
                    }
                    for option in options
                        .iter()
                        .filter(|o| o.id != "bitrate" && o.id != "maxrate")
                    {
                        option_row(ui, option, video, true);
                    }
                });
            ui.add_space(spacing::S);
            extra_box(ui, video, extra_text);
            ui.add_space(spacing::S);
            ui.horizontal(|ui| {
                let busy = matches!(test, TestState::Testing);
                if ui
                    .add_enabled(!busy, egui::Button::new("Test settings"))
                    .on_hover_text("Encodes one second with these settings, as Start will")
                    .clicked()
                {
                    request = Some(AdvancedRequest::TestSettings);
                }
                test_result(ui, video, test);
            });
        });
    request
}

/// The rate control: constant quality (the Quality slider) or an average
/// bitrate, with an optional peak rate.
fn rate_control(ui: &mut egui::Ui, video: &mut VideoSettings) {
    let average = video.advanced.contains_key("bitrate");
    ui.label("Rate control");
    ui.horizontal(|ui| {
        let mut mode = average;
        ui.radio_value(&mut mode, false, "constant quality");
        ui.radio_value(&mut mode, true, "average bitrate");
        if mode != average {
            set_bitrate_mode(video, mode, DEFAULT_BITRATE_KBPS);
        }
        let mut kbps: i64 = video
            .advanced
            .get("bitrate")
            .and_then(|v| v.parse().ok())
            .unwrap_or(4000);
        let before = kbps;
        ui.add_enabled_ui(average, |ui| {
            ui.add(
                egui::DragValue::new(&mut kbps)
                    .range(100..=200_000)
                    .suffix(" kbit/s"),
            )
            .on_disabled_hover_text("Choose the average bitrate to use it");
        });
        if average && kbps != before {
            video
                .advanced
                .insert("bitrate".to_owned(), kbps.to_string());
        }
    });
    ui.end_row();
    if let Some(maxrate) = options_of(video.codec).iter().find(|o| o.id == "maxrate") {
        option_row(ui, maxrate, video, average);
    }
}

/// One option: a `set` box (unset means the encoder's own default) and its
/// value. A set option is marked `*` on its label.
fn option_row(ui: &mut egui::Ui, option: &OptionSpec, video: &mut VideoSettings, enabled: bool) {
    let mut on = video.advanced.contains_key(option.id);
    let mut value = video
        .advanced
        .get(option.id)
        .cloned()
        .unwrap_or_else(|| option.default.to_owned());
    let before = (on, value.clone());
    let label = if on {
        format!("{} *", option.label)
    } else {
        option.label.to_owned()
    };
    ui.label(label).on_hover_text(option.help);
    ui.horizontal(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            ui.checkbox(&mut on, "set");
            ui.add_enabled_ui(on, |ui| match option.kind {
                OptionKind::Int { min, max } => {
                    let mut n: i64 = value.parse().unwrap_or(min);
                    ui.add(egui::DragValue::new(&mut n).range(min..=max));
                    value = n.to_string();
                }
                OptionKind::Choice(items) => {
                    let shown = option.choice_label(&value).unwrap_or("automatic");
                    egui::ComboBox::from_id_salt(option.id)
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for (v, label) in items {
                                ui.selectable_value(&mut value, (*v).to_owned(), *label);
                            }
                        });
                }
            });
        });
    });
    ui.end_row();
    if (on, value.clone()) != before {
        if on {
            video.advanced.insert(option.id.to_owned(), value);
        } else {
            video.advanced.remove(option.id);
        }
    }
}

/// The Extra options box: one `name=value` per line; lines that cannot be
/// used are listed under it and stop the pack from starting.
fn extra_box(ui: &mut egui::Ui, video: &mut VideoSettings, extra_text: &mut String) {
    ui.label("Extra options")
        .on_hover_text("name=value per line: an ffmpeg option the encoder lists");
    let response = ui.add(
        egui::TextEdit::multiline(extra_text)
            .font(egui::TextStyle::Monospace)
            .desired_rows(3)
            .hint_text("bf=2"),
    );
    if response.changed() {
        set_extra_text(video, extra_text);
    }
    for problem in extra_problems(video.codec, extra_text) {
        ui.colored_label(colour::DANGER, problem);
    }
}

/// The result of the last test of these settings, if it is for these settings.
fn test_result(ui: &mut egui::Ui, video: &VideoSettings, test: &TestState) {
    match (test, test.outcome_for(video)) {
        (TestState::Testing, _) => ui.weak("Testing..."),
        (_, Some(Ok(()))) => ui.colored_label(colour::TEXT, "Works with this encoder"),
        (_, Some(Err(why))) => ui.colored_label(colour::DANGER, why),
        (TestState::Done { .. }, None) => ui.weak("Settings changed since the last test"),
        (TestState::NotTested, None) => ui.weak("Not tested"),
    };
}
