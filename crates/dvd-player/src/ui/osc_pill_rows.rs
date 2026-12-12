//! The rows of the floating controller: the DVD control group, transport
//! with volume and fullscreen, the seek bar, and "open a file" when empty.

use dvd_core::vm::{Event, MenuKind};
use dvd_ui_theme::colour;
use eframe::egui::{Align, Color32, Layout, Rect, RichText, Sense, Slider, Ui, UiBuilder, vec2};

use super::control_targets::{ControlTargets, names};
use super::format_time;
use super::icons::{self, Icon};
use super::osc_pill::OscModel;
use super::seek_bar;
use super::track_menus::menu_button;
use crate::input::PlayerCommand;

/// Height of a control row in points.
pub(super) const ROW: f32 = 30.0;
/// Height of the seek bar row in points.
pub(super) const SEEK_ROW: f32 = 20.0;

/// The DVD control group: menus on the left, stream menus on the right.
pub(super) fn dvd_row(
    ui: &mut Ui,
    model: &OscModel,
    targets: &mut ControlTargets,
    out: &mut Vec<PlayerCommand>,
) {
    row(ui, ROW, |ui| {
        for (name, label, kind) in [
            (names::ROOT_MENU, "Root Menu", MenuKind::Root),
            (names::TITLE_MENU, "Title Menu", MenuKind::Title),
        ] {
            let r = ui.button(label);
            targets.record(name, &r);
            if r.clicked() {
                out.push(PlayerCommand::Vm(Event::MenuCall(kind)));
            }
        }
        if let Some(scope) = model.seek_scope {
            let r = ui.button(scope.label());
            if r.clicked() {
                out.push(PlayerCommand::CycleSeekScope);
            }
            targets.record(names::SEEK_SCOPE, &r);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(angles) = &model.menus.angles {
                menu_button(ui, names::ANGLE_MENU, "Angle", angles, targets, out);
            }
            menu_button(
                ui,
                names::SUBTITLE_MENU,
                "Subtitles",
                &model.menus.subtitles,
                targets,
                out,
            );
            menu_button(
                ui,
                names::AUDIO_MENU,
                "Audio",
                &model.menus.audio,
                targets,
                out,
            );
        });
    });
}

/// Volume on the left, transport in the middle, fullscreen on the right.
pub(super) fn main_row(
    ui: &mut Ui,
    model: &OscModel,
    targets: &mut ControlTargets,
    out: &mut Vec<PlayerCommand>,
) {
    let full = ui.available_rect_before_wrap();
    let rect = Rect::from_min_size(full.min, vec2(full.width(), ROW));
    ui.allocate_rect(rect, Sense::hover());
    let zone = |ui: &mut Ui, r: Rect, layout: Layout, add: &mut dyn FnMut(&mut Ui)| {
        ui.scope_builder(UiBuilder::new().max_rect(r).layout(layout), |ui| add(ui));
    };
    zone(ui, rect, Layout::left_to_right(Align::Center), &mut |ui| {
        let icon = if model.muted {
            Icon::Muted
        } else {
            Icon::Volume
        };
        if icon_button(ui, icon, names::MUTE, targets) {
            out.push(PlayerCommand::ToggleMute);
        }
        let mut v = model.volume;
        ui.spacing_mut().slider_width = 84.0;
        let r = ui.add(Slider::new(&mut v, 0.0..=100.0).show_value(false));
        targets.record(names::VOLUME, &r);
        if r.changed() {
            out.push(PlayerCommand::SetVolume(v));
        }
    });
    let centre = Rect::from_center_size(rect.center(), vec2(3.0 * 34.0, ROW));
    zone(
        ui,
        centre,
        Layout::left_to_right(Align::Center),
        &mut |ui| {
            let play = if model.paused {
                Icon::Play
            } else {
                Icon::Pause
            };
            for (icon, name, command) in [
                (
                    Icon::PrevChapter,
                    names::PREV_CHAPTER,
                    PlayerCommand::PrevChapter,
                ),
                (play, names::PLAY_PAUSE, PlayerCommand::TogglePause),
                (
                    Icon::NextChapter,
                    names::NEXT_CHAPTER,
                    PlayerCommand::NextChapter,
                ),
            ] {
                if icon_button(ui, icon, name, targets) {
                    out.push(command);
                }
            }
        },
    );
    zone(ui, rect, Layout::right_to_left(Align::Center), &mut |ui| {
        let icon = if model.fullscreen {
            Icon::ExitFullscreen
        } else {
            Icon::Fullscreen
        };
        if icon_button(ui, icon, names::FULLSCREEN, targets) {
            out.push(PlayerCommand::ToggleFullscreen);
        }
        if !model.interactive {
            menu_button(
                ui,
                names::SUBTITLE_MENU,
                "Subtitles",
                &model.menus.subtitles,
                targets,
                out,
            );
            menu_button(
                ui,
                names::AUDIO_MENU,
                "Audio",
                &model.menus.audio,
                targets,
                out,
            );
        }
    });
}

/// Elapsed time, the seek bar, total time.
pub(super) fn seek_row(
    ui: &mut Ui,
    model: &OscModel,
    targets: &mut ControlTargets,
    out: &mut Vec<PlayerCommand>,
) {
    row(ui, SEEK_ROW, |ui| {
        let time = |t: f64| {
            RichText::new(format_time(t))
                .monospace()
                .color(colour::TEXT_MUTED)
        };
        ui.label(time(model.seek.position));
        let rest = ui.available_width() - 58.0;
        let (r, target) = seek_bar::show(ui, &model.seek, rest.max(40.0));
        targets.record(names::SEEK_BAR, &r);
        if let Some(t) = target {
            out.push(PlayerCommand::SeekTo(t));
        }
        ui.label(time(model.seek.length));
    });
}

pub(super) fn open_row(ui: &mut Ui, targets: &mut ControlTargets, out: &mut Vec<PlayerCommand>) {
    row(ui, ROW, |ui| {
        let r = ui.button("Open a file");
        targets.record(names::OPEN, &r);
        if r.clicked() {
            out.push(PlayerCommand::Open);
        }
        ui.label(RichText::new("or drop one on the window").color(colour::TEXT_MUTED));
    });
}

fn row(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, height), Layout::left_to_right(Align::Center), add);
}

/// A round icon button; true when clicked.
fn icon_button(ui: &mut Ui, icon: Icon, name: &str, targets: &mut ControlTargets) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    if r.hovered() {
        ui.painter()
            .circle_filled(rect.center(), 14.0, Color32::from_white_alpha(30));
    }
    let size = if name == names::PLAY_PAUSE {
        18.0
    } else {
        14.0
    };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        colour::TEXT,
    );
    targets.record(name, &r);
    r.clicked()
}
