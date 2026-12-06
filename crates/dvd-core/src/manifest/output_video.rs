//! Facts about the packed output's picture: the video track, its frame
//! size and aspect, and where each domain's source frame lands in it.

use serde::{Deserialize, Serialize};

/// The output video track, filled by the packer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoInfo {
    /// Matroska track number of the video track (read back from the file).
    pub track: u32,
    /// Encoded frame size `[width, height]` in storage pixels.
    pub storage: [u32; 2],
    /// Display aspect ratio of the encoded frame, `"16:9"` or `"4:3"`.
    pub dar: String,
    /// Television standard of the source: `"NTSC"` or `"PAL"`.
    pub standard: String,
}

/// Where a domain's source frame sits inside the output frame.
///
/// Button rectangles of the domain are stored already mapped into output
/// pixels; overlay images stay in source pixels (`source` size) and are
/// drawn scaled into `rect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayPlacement {
    /// Source storage size `[width, height]`: the frame overlay images use.
    pub source: [u32; 2],
    /// `[x0, y0, x1, y1]` in output pixels, end exclusive.
    pub rect: [u32; 4],
}

impl OverlayPlacement {
    /// The identity placement of a `width` x `height` frame.
    pub fn identity(width: u32, height: u32) -> Self {
        Self {
            source: [width, height],
            rect: [0, 0, width, height],
        }
    }

    /// Maps an inclusive source-pixel rectangle `[x0, y0, x1, y1]` into an
    /// inclusive output-pixel rectangle.
    pub fn map_rect(&self, r: [u16; 4]) -> [u16; 4] {
        let [w, h] = self.source.map(|v| f64::from(v.max(1)));
        let [ox, oy, ex, ey] = self.rect.map(f64::from);
        let (sx, sy) = ((ex - ox) / w, (ey - oy) / h);
        let clamp = |v: f64| v.round().clamp(0.0, f64::from(u16::MAX)) as u16;
        let start = |v: u16, s: f64, o: f64| clamp(o + f64::from(v) * s);
        let end = |v: u16, s: f64, o: f64| clamp(o + (f64::from(v) + 1.0) * s).saturating_sub(1);
        [
            start(r[0], sx, ox),
            start(r[1], sy, oy),
            end(r[2], sx, ox),
            end(r[3], sy, oy),
        ]
    }
}
