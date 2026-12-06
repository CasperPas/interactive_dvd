//! A plain RGBA image and its PNG encoding.

use crate::error::SpuError;

/// Straight (not premultiplied) RGBA pixels, row-major.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    /// A fully transparent image.
    pub fn transparent(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Sets the pixel at (`x`, `y`); out-of-range writes are ignored.
    pub fn put(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        if x < self.width && y < self.height {
            let at = (y as usize * self.width as usize + x as usize) * 4;
            self.pixels[at..at + 4].copy_from_slice(&rgba);
        }
    }

    /// The pixel at (`x`, `y`), transparent when out of range.
    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        if x < self.width && y < self.height {
            let at = (y as usize * self.width as usize + x as usize) * 4;
            [0, 1, 2, 3].map(|i| self.pixels[at + i])
        } else {
            [0; 4]
        }
    }

    /// Encodes as an 8-bit RGBA PNG. The output depends only on the pixels,
    /// so identical images give identical bytes.
    pub fn to_png(&self) -> Result<Vec<u8>, SpuError> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.pixels)?;
        writer.finish()?;
        Ok(out)
    }
}
