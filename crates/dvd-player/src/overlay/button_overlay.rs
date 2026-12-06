//! Menu button overlays: which images to draw where, hit testing, and
//! painting them over the video.
//!
//! The base image covers the domain's source frame and is drawn scaled into
//! `domains[d].overlay.rect`; a button image covers the button rectangle,
//! which the manifest stores in output pixels (inclusive). The selected
//! button shows its `select` image, or its `action` image while activated.

use dvd_core::manifest::{ButtonSet, OverlayPlacement};
use eframe::egui::{Color32, Painter, Rect, pos2};

use super::overlay_textures::OverlayTextures;
use super::video_rect::VideoRect;

/// One image to draw: its name in the overlay archive and its rectangle in
/// output storage pixels, `[x0, y0, x1, y1)`.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayLayer {
    pub image: String,
    pub rect: [f32; 4],
}

/// A button set on screen.
#[derive(Debug, Clone, Copy)]
pub struct OverlayView<'a> {
    pub set: &'a ButtonSet,
    pub selected: u8,
    pub activated: bool,
    pub placement: OverlayPlacement,
}

/// The button whose (inclusive) rectangle holds storage point `(x, y)`.
pub fn hit_test(set: &ButtonSet, x: f32, y: f32) -> Option<u8> {
    set.buttons
        .iter()
        .find(|b| {
            let [x0, y0, x1, y1] = b.rect.map(f32::from);
            x >= x0 && x < x1 + 1.0 && y >= y0 && y < y1 + 1.0
        })
        .map(|b| b.id)
}

/// The images of `view`, bottom to top.
pub fn layers(view: &OverlayView<'_>) -> Vec<OverlayLayer> {
    let mut out = Vec::new();
    if let Some(base) = &view.set.base {
        out.push(OverlayLayer {
            image: base.clone(),
            rect: view.placement.rect.map(|v| v as f32),
        });
    }
    let button = usize::from(view.selected)
        .checked_sub(1)
        .and_then(|i| view.set.buttons.get(i));
    if let Some(b) = button {
        let image = if view.activated { &b.action } else { &b.select };
        if let Some(image) = image {
            let [x0, y0, x1, y1] = b.rect.map(f32::from);
            out.push(OverlayLayer {
                image: image.clone(),
                rect: [x0, y0, x1 + 1.0, y1 + 1.0],
            });
        }
    }
    out
}

/// Paints `layers` over the video placed at `video`.
pub fn paint(
    painter: &Painter,
    textures: &mut OverlayTextures,
    video: &VideoRect,
    layers: &[OverlayLayer],
) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    for layer in layers {
        let Some(texture) = textures.get(painter.ctx(), &layer.image) else {
            continue;
        };
        let [x0, y0, x1, y1] = video.rect_to_window(layer.rect);
        painter.image(
            texture,
            Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)),
            uv,
            Color32::WHITE,
        );
    }
}
