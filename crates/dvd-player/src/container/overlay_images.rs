//! Overlay PNG decoding into 8-bit RGBA, with size limits.

use std::io::Cursor;

use png::{ColorType, Decoder, Limits, Transformations};

use super::container_error::ContainerError;

/// Largest accepted width or height of an overlay image.
pub const MAX_IMAGE_SIDE: u32 = 4096;
/// Decoder allocation limit per image.
const MAX_DECODE_BYTES: usize = 80 * 1024 * 1024;

/// A decoded overlay image, unpremultiplied RGBA rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decodes PNG `bytes` (named `name` for errors) into RGBA.
pub fn decode_png(name: &str, bytes: &[u8]) -> Result<OverlayImage, ContainerError> {
    let fail = |message: String| ContainerError::Image {
        name: name.to_owned(),
        message,
    };
    let mut decoder = Decoder::new_with_limits(
        Cursor::new(bytes),
        Limits {
            bytes: MAX_DECODE_BYTES,
        },
    );
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| fail(e.to_string()))?;
    let (width, height) = reader.info().size();
    if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(fail(format!(
            "{width}x{height} is outside 1..={MAX_IMAGE_SIDE} pixels"
        )));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| fail("image too large".to_owned()))?;
    let mut buf = vec![0u8; size];
    let frame = reader
        .next_frame(&mut buf)
        .map_err(|e| fail(e.to_string()))?;
    buf.truncate(frame.buffer_size());
    let pixels = (width * height) as usize;
    let rgba = match frame.color_type {
        ColorType::Rgba => buf,
        ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[v, a]| [v, v, v, a])
            .collect(),
        ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        ColorType::Indexed => return Err(fail("palette not expanded".to_owned())),
    };
    if rgba.len() != pixels * 4 {
        return Err(fail("unexpected pixel buffer size".to_owned()));
    }
    Ok(OverlayImage {
        width,
        height,
        rgba,
    })
}
