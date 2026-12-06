//! A subpicture unit decoded to pixel codes, clamped to the frame.

use crate::error::SpuError;
use crate::rle_decode::decode_fields;
use crate::spu_unit::{SpuControl, parse_control};

/// Pixel codes (0..3) of a subpicture plus the colours and contrasts it
/// assigns to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSpu {
    pub control: SpuControl,
    /// Left and top of the stored pixels on the frame.
    pub x: u32,
    pub y: u32,
    /// Stored size: the display area clipped to the frame.
    pub width: u32,
    pub height: u32,
    /// Row-major pixel codes, `width * height` entries.
    pub codes: Vec<u8>,
}

impl DecodedSpu {
    /// Decodes `unit` for a `frame_width` x `frame_height` frame. A display
    /// area outside the frame yields an empty (0 x 0) image.
    pub fn decode(unit: &[u8], frame_width: u32, frame_height: u32) -> Result<Self, SpuError> {
        let control = parse_control(unit)?;
        let a = control.area;
        let line_width = usize::from(a.x2.saturating_sub(a.x1)) + 1;
        let line_count = usize::from(a.y2.saturating_sub(a.y1)) + 1;
        let (x, y) = (u32::from(a.x1), u32::from(a.y1));
        let width = (line_width as u32).min(frame_width.saturating_sub(x));
        let height = (line_count as u32).min(frame_height.saturating_sub(y));
        let size = usize::from(u16::from_be_bytes([unit[0], unit[1]])).min(unit.len());
        let codes = decode_fields(
            &unit[..size],
            control.field_offsets,
            line_width,
            line_count,
            width as usize,
            height as usize,
        );
        Ok(Self {
            control,
            x,
            y,
            width,
            height,
            codes,
        })
    }

    /// Pixel code at frame position (`fx`, `fy`); `None` outside the image.
    pub fn code_at(&self, fx: u32, fy: u32) -> Option<u8> {
        let (dx, dy) = (fx.checked_sub(self.x)?, fy.checked_sub(self.y)?);
        if dx >= self.width || dy >= self.height {
            return None;
        }
        Some(self.codes[(dy * self.width + dx) as usize])
    }
}
