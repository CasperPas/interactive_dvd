//! The seek bar: progress, chapter marks, the time under the pointer, and
//! click or drag to seek. For interactive files it spans the current PGC
//! (the range a user seek may reach, from the seek guard) and is disabled
//! while the guard would refuse a seek (menus, stills, prohibited).

use dvd_ui_theme::colour;
use eframe::egui::{
    Color32, CornerRadius, FontId, Id, LayerId, Order, Rect, Response, Sense, Ui, pos2, vec2,
};

use super::format_time;

/// What the bar shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeekBarModel {
    /// Seconds from the start of the range.
    pub position: f64,
    /// Length of the range in seconds (0: nothing to seek).
    pub length: f64,
    pub enabled: bool,
    /// Chapter starts in seconds from the start of the range.
    pub chapters: Vec<f64>,
}

const HEIGHT: f32 = 18.0;
const TRACK: f32 = 4.0;
const TRACK_HOVER: f32 = 6.0;

/// Draws the bar across `width`; returns its response and a seek target
/// when the user clicked or let go after dragging.
pub fn show(ui: &mut Ui, model: &SeekBarModel, width: f32) -> (Response, Option<f64>) {
    let usable = model.enabled && model.length > 0.0;
    let sense = if usable {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), sense);
    let drag_id = response.id.with("drag");
    let fraction_at = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;

    let mut target = None;
    let mut shown = model.position;
    if usable {
        if let Some(p) = response.interact_pointer_pos() {
            let t = fraction_at(p.x) * model.length;
            ui.data_mut(|d| d.insert_temp(drag_id, t));
        }
        if response.dragged() {
            shown = ui.data(|d| d.get_temp(drag_id)).unwrap_or(shown);
        }
        if response.drag_stopped() || response.clicked() {
            target = ui.data_mut(|d| d.remove_temp::<f64>(drag_id));
        }
    }

    let hovered = usable && (response.hovered() || response.dragged());
    let h = if hovered { TRACK_HOVER } else { TRACK };
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), h));
    let painter = ui.painter();
    let radius = CornerRadius::same((h / 2.0) as u8);
    let base = Color32::from_white_alpha(if usable { 60 } else { 30 });
    painter.rect_filled(track, radius, base);
    if model.length > 0.0 {
        let f = (shown / model.length).clamp(0.0, 1.0) as f32;
        let done = Rect::from_min_max(
            track.min,
            pos2(track.left() + f * track.width(), track.max.y),
        );
        let fill = if usable {
            colour::ACCENT
        } else {
            colour::TEXT_MUTED
        };
        painter.rect_filled(done, radius, fill);
        // Chapter marks: short gaps in the track.
        for &c in &model.chapters {
            let x = track.left() + (c / model.length).clamp(0.0, 1.0) as f32 * track.width();
            let mark = Rect::from_center_size(pos2(x, track.center().y), vec2(2.0, h + 2.0));
            painter.rect_filled(mark, 0.0, Color32::from_black_alpha(170));
        }
        if hovered {
            let knob = pos2(track.left() + f * track.width(), track.center().y);
            painter.circle_filled(knob, 6.0, colour::TEXT);
        }
    }
    if hovered && let Some(p) = response.hover_pos() {
        time_bubble(ui, rect, p.x, fraction_at(p.x) * model.length, model);
    }
    (response, target)
}

/// The time (and chapter number) under the pointer, above the bar.
fn time_bubble(ui: &Ui, bar: Rect, x: f32, t: f64, model: &SeekBarModel) {
    let chapter = 1 + model.chapters.iter().filter(|&&c| c <= t).count();
    let text = if model.chapters.is_empty() {
        format_time(t)
    } else {
        format!("{}  ·  Chapter {chapter}", format_time(t))
    };
    let layer = LayerId::new(Order::Tooltip, Id::unique("seek_bar_time"));
    let painter = ui.ctx().layer_painter(layer);
    let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), colour::TEXT);
    let size = galley.size() + vec2(12.0, 6.0);
    let centre = pos2(
        x.clamp(bar.left() + size.x / 2.0, bar.right() - size.x / 2.0),
        bar.top() - 4.0 - size.y / 2.0,
    );
    let bubble = Rect::from_center_size(centre, size);
    painter.rect_filled(
        bubble,
        CornerRadius::same(5),
        Color32::from_black_alpha(210),
    );
    painter.galley(bubble.center() - galley.size() / 2.0, galley, colour::TEXT);
}
