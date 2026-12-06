//! Pointer hover and click on menu buttons.

use dvd_core::manifest::ButtonSet;

use crate::overlay::button_overlay::hit_test;
use crate::overlay::video_rect::VideoRect;

/// What a pointer gesture asks of the runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerAction {
    /// Highlight button `n`.
    Select(u8),
    /// Highlight button `n` (if needed), then activate it.
    SelectAndActivate(u8),
}

/// The button under window point `(x, y)`.
pub fn button_at(set: &ButtonSet, video: &VideoRect, x: f32, y: f32) -> Option<u8> {
    let (sx, sy) = video.to_storage(x, y)?;
    hit_test(set, sx, sy)
}

/// Hovering selects the button under the pointer when it is not selected.
pub fn on_hover(
    set: &ButtonSet,
    selected: u8,
    video: &VideoRect,
    x: f32,
    y: f32,
) -> Option<PointerAction> {
    button_at(set, video, x, y)
        .filter(|&n| n != selected)
        .map(PointerAction::Select)
}

/// A click activates the button under the pointer.
pub fn on_click(set: &ButtonSet, video: &VideoRect, x: f32, y: f32) -> Option<PointerAction> {
    button_at(set, video, x, y).map(PointerAction::SelectAndActivate)
}
