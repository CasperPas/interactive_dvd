//! PGC subpicture palette (Y, Cr, Cb) to RGB, and contrast to alpha.
//!
//! The palette is video-range BT.601, like the MPEG video it is drawn on,
//! so it is expanded the same way (16..235 luma to 0..255), matching
//! ffmpeg's `dvdsub` decoder with `-ifo_palette`.

use dvd_parser::model::PaletteEntry;

/// 16 RGB colours.
pub type RgbPalette = [[u8; 3]; 16];

/// Converts one palette entry to RGB.
pub fn ycrcb_to_rgb(y: u8, cr: u8, cb: u8) -> [u8; 3] {
    let y = 1.164 * (f64::from(y) - 16.0);
    let cr = f64::from(cr) - 128.0;
    let cb = f64::from(cb) - 128.0;
    let clamp = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    [
        clamp(y + 1.596 * cr),
        clamp(y - 0.813 * cr - 0.391 * cb),
        clamp(y + 2.018 * cb),
    ]
}

/// Converts a PGC palette; missing entries become black.
pub fn rgb_palette(entries: &[PaletteEntry]) -> RgbPalette {
    let mut out = [[0u8; 3]; 16];
    for (slot, e) in out.iter_mut().zip(entries) {
        *slot = ycrcb_to_rgb(e.y, e.cr, e.cb);
    }
    out
}

/// RGBA for palette index `index` at contrast `contrast` (0..15).
pub fn rgba(palette: &RgbPalette, index: u8, contrast: u8) -> [u8; 4] {
    let [r, g, b] = palette[usize::from(index & 0xF)];
    [r, g, b, (contrast & 0xF) * 17]
}
