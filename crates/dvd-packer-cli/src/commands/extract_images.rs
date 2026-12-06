//! Stores the images of a rendered button set as PNGs in the overlay store.

use std::io;

use dvd_spu::{OverlayStore, RenderedButtonSet};

use super::extract_records::ImageNames;

/// PNG-encodes and stores the base and every button's select/action image.
pub fn store_images(store: &OverlayStore, images: &RenderedButtonSet) -> io::Result<ImageNames> {
    let put = |img: &dvd_spu::RgbaImage| -> io::Result<String> {
        let png = img.to_png().map_err(io::Error::other)?;
        store.put(&png)
    };
    let mut names = ImageNames {
        base: Some(put(&images.base)?),
        buttons: Vec::with_capacity(images.buttons.len()),
    };
    for button in &images.buttons {
        names.buttons.push(match button {
            Some(b) => (Some(put(&b.select)?), Some(put(&b.action)?)),
            None => (None, None),
        });
    }
    Ok(names)
}
