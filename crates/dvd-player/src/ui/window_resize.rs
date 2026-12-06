//! Resize borders of the borderless window: thin invisible strips along
//! the edges and corners that show the resize cursor and hand the drag to
//! the system (so snapping and the size limits stay the system's).

use eframe::egui::{self, CursorIcon, Id, Rect, ResizeDirection, Sense, Ui, ViewportCommand, pos2};

/// Width of the grab strips in points.
const RESIZE_BORDER: f32 = 5.0;

/// Invisible borders and corners that start a system resize.
pub(super) fn resize_borders(ui: &mut Ui, ctx: &egui::Context, area: Rect) {
    use ResizeDirection as D;
    let b = RESIZE_BORDER;
    let (l, r, t, bo) = (area.left(), area.right(), area.top(), area.bottom());
    let zones = [
        (
            D::NorthWest,
            Rect::from_min_max(pos2(l, t), pos2(l + b, t + b)),
            CursorIcon::ResizeNorthWest,
        ),
        (
            D::NorthEast,
            Rect::from_min_max(pos2(r - b, t), pos2(r, t + b)),
            CursorIcon::ResizeNorthEast,
        ),
        (
            D::SouthWest,
            Rect::from_min_max(pos2(l, bo - b), pos2(l + b, bo)),
            CursorIcon::ResizeSouthWest,
        ),
        (
            D::SouthEast,
            Rect::from_min_max(pos2(r - b, bo - b), pos2(r, bo)),
            CursorIcon::ResizeSouthEast,
        ),
        (
            D::North,
            Rect::from_min_max(pos2(l + b, t), pos2(r - b, t + b)),
            CursorIcon::ResizeNorth,
        ),
        (
            D::South,
            Rect::from_min_max(pos2(l + b, bo - b), pos2(r - b, bo)),
            CursorIcon::ResizeSouth,
        ),
        (
            D::West,
            Rect::from_min_max(pos2(l, t + b), pos2(l + b, bo - b)),
            CursorIcon::ResizeWest,
        ),
        (
            D::East,
            Rect::from_min_max(pos2(r - b, t + b), pos2(r, bo - b)),
            CursorIcon::ResizeEast,
        ),
    ];
    for (dir, rect, cursor) in zones {
        let resp = ui.interact(rect, Id::unique(("resize", dir as u8)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(cursor);
        }
        if resp.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}
