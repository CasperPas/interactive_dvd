//! The floating controller ("pill") over the bottom of the video: the DVD
//! control group (interactive files only), transport and volume, the seek
//! bar with chapter marks and times. It floats over the video (the video
//! keeps the whole window) on a blurred or flat backdrop and fades with
//! the title bar (see `osc_fade`).

use dvd_ui_theme::{colour, spacing};
use eframe::egui::{self, Color32, Id, Order, Rect, RichText, Ui, UiBuilder, pos2, vec2};

use super::backdrop_blur::Backdrop;
use super::control_targets::ControlTargets;
use super::osc_pill_rows::{ROW, SEEK_ROW, dvd_row, main_row, open_row, seek_row};
use super::seek_bar::SeekBarModel;
use super::track_menus::TrackMenus;
use crate::dvd::seek_guard::SeekScope;
use crate::input::PlayerCommand;

const MAX_WIDTH: f32 = 680.0;
const MARGIN: f32 = 16.0;
const PAD: f32 = 10.0;

/// Everything the pill shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OscModel {
    pub has_file: bool,
    pub interactive: bool,
    pub paused: bool,
    pub seek: SeekBarModel,
    pub volume: f64,
    pub muted: bool,
    pub fullscreen: bool,
    /// Seek range for interactive files (the toggle button's label).
    pub seek_scope: Option<SeekScope>,
    pub menus: TrackMenus,
    /// Shown above the controls (for example why menus are unavailable).
    pub notice: Option<String>,
    /// Fade (0 hidden .. 1 shown).
    pub opacity: f32,
}

/// Where the pill is for `model` inside the window `area`.
pub fn pill_rect(area: Rect, model: &OscModel) -> Rect {
    let rows = if !model.has_file {
        ROW
    } else {
        ROW + SEEK_ROW
            + spacing::S
            + if model.interactive {
                ROW + spacing::XS
            } else {
                0.0
            }
            + if model.notice.is_some() { 18.0 } else { 0.0 }
    };
    let w = (area.width() - 2.0 * MARGIN).clamp(200.0, MAX_WIDTH);
    let h = rows + 2.0 * PAD;
    Rect::from_min_size(
        pos2(area.center().x - w / 2.0, area.bottom() - MARGIN - h),
        vec2(w, h),
    )
}

/// Draws the pill; returns the commands clicked.
pub fn show(
    ctx: &egui::Context,
    area: Rect,
    model: &OscModel,
    backdrop: &Backdrop,
    targets: &mut ControlTargets,
) -> Vec<PlayerCommand> {
    let mut out = Vec::new();
    if model.opacity <= 0.01 {
        return out;
    }
    let rect = pill_rect(area, model);
    egui::Area::new(Id::unique("osc_pill"))
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            backdrop.paint(ui.painter(), rect, model.opacity);
            ui.set_opacity(model.opacity);
            let inner = rect.shrink2(vec2(PAD + 4.0, PAD));
            ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                ui.spacing_mut().item_spacing = vec2(spacing::S, spacing::XS);
                glass_visuals(ui);
                if !model.has_file {
                    open_row(ui, targets, &mut out);
                    return;
                }
                if let Some(notice) = &model.notice {
                    ui.label(RichText::new(notice).small().color(colour::WARNING));
                }
                if model.interactive {
                    dvd_row(ui, model, targets, &mut out);
                }
                main_row(ui, model, targets, &mut out);
                seek_row(ui, model, targets, &mut out);
            });
        });
    out
}

/// Widget colours that read on the dark glass of the pill: translucent
/// white fills instead of the solid surfaces of the theme, and the slider
/// filled with the accent up to its value.
fn glass_visuals(ui: &mut Ui) {
    let v = ui.visuals_mut();
    let w = &mut v.widgets;
    w.inactive.weak_bg_fill = Color32::from_white_alpha(22);
    w.inactive.bg_fill = Color32::from_white_alpha(70);
    w.hovered.weak_bg_fill = Color32::from_white_alpha(44);
    w.hovered.bg_fill = colour::TEXT;
    w.active.weak_bg_fill = Color32::from_white_alpha(60);
    w.active.bg_fill = colour::TEXT;
    w.open.weak_bg_fill = Color32::from_white_alpha(44);
    w.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    v.slider_trailing_fill = true;
    v.selection.bg_fill = colour::ACCENT;
}
