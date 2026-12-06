//! Renders a button set the way a player shows it: the base subpicture with
//! its own colours, and per button a selected and an activated image that
//! recolour the same subpicture pixels inside the button rectangle.
//!
//! Highlight colours come from the HLI colour table: colour group `n`
//! holds a selection and an action word; each has four palette indices in
//! the top 16 bits and four contrasts in the low 16 bits, pixel code 3 in
//! the highest nibble. Colour group 0 means no highlight colours: the
//! button images then repeat the base pixels.
//!
//! The base image covers the whole frame. Button images cover only the
//! (inclusive) button rectangle and replace the base inside it; pixels the
//! subpicture does not cover stay transparent.

use dvd_parser::vob::PciButton;

use crate::decoded_spu::DecodedSpu;
use crate::palette::{RgbPalette, rgba};
use crate::rgba_image::RgbaImage;

/// Images of one button set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedButtonSet {
    pub base: RgbaImage,
    /// One entry per button; `None` when the rectangle lies outside the frame
    /// or is reversed.
    pub buttons: Vec<Option<ButtonImages>>,
}

/// Selected and activated look of one button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonImages {
    pub select: RgbaImage,
    pub action: RgbaImage,
}

/// Renders `buttons` over `spu` (or over nothing when the set has no
/// subpicture) on a `frame` = (width, height) frame.
pub fn render_button_set(
    spu: Option<&DecodedSpu>,
    palette: &RgbPalette,
    buttons: &[PciButton],
    color_table: &[[u32; 2]; 3],
    frame: (u32, u32),
) -> RenderedButtonSet {
    let mut base = RgbaImage::transparent(frame.0, frame.1);
    if let Some(spu) = spu {
        for dy in 0..spu.height {
            for dx in 0..spu.width {
                let code = usize::from(spu.codes[(dy * spu.width + dx) as usize]);
                let c = &spu.control;
                base.put(
                    spu.x + dx,
                    spu.y + dy,
                    rgba(palette, c.colors[code], c.contrast[code]),
                );
            }
        }
    }
    let buttons = buttons
        .iter()
        .map(|b| {
            let words = usize::from(b.color_group)
                .checked_sub(1)
                .and_then(|g| color_table.get(g));
            Some(ButtonImages {
                select: render_button(spu, palette, &base, b, words.map(|w| w[0]), frame)?,
                action: render_button(spu, palette, &base, b, words.map(|w| w[1]), frame)?,
            })
        })
        .collect();
    RenderedButtonSet { base, buttons }
}

/// One button image; `word` is the highlight colour word, `None` to keep
/// the base colours.
fn render_button(
    spu: Option<&DecodedSpu>,
    palette: &RgbPalette,
    base: &RgbaImage,
    b: &PciButton,
    word: Option<u32>,
    frame: (u32, u32),
) -> Option<RgbaImage> {
    let (x0, y0) = (u32::from(b.x_start), u32::from(b.y_start));
    let x1 = u32::from(b.x_end).min(frame.0.checked_sub(1)?);
    let y1 = u32::from(b.y_end).min(frame.1.checked_sub(1)?);
    if x1 < x0 || y1 < y0 {
        return None;
    }
    let mut img = RgbaImage::transparent(x1 - x0 + 1, y1 - y0 + 1);
    for fy in y0..=y1 {
        for fx in x0..=x1 {
            let pixel = match (word, spu.and_then(|s| s.code_at(fx, fy))) {
                (Some(w), Some(code)) => {
                    let shift = 4 * u32::from(code);
                    rgba(palette, (w >> (16 + shift)) as u8, (w >> shift) as u8)
                }
                _ => base.get(fx, fy),
            };
            img.put(fx - x0, fy - y0, pixel);
        }
    }
    Some(img)
}
