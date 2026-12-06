//! GPU textures of the overlay images, uploaded on first use.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};

use crate::container::OverlayImage;

/// Overlay images of the open file and their uploaded textures.
#[derive(Default)]
pub struct OverlayTextures {
    images: Arc<HashMap<String, OverlayImage>>,
    uploaded: HashMap<String, TextureHandle>,
}

impl std::fmt::Debug for OverlayTextures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlayTextures")
            .field("images", &self.images.len())
            .field("uploaded", &self.uploaded.len())
            .finish()
    }
}

impl OverlayTextures {
    /// Replaces the image set (a new file); old textures are released.
    pub fn set_images(&mut self, images: Arc<HashMap<String, OverlayImage>>) {
        self.images = images;
        self.uploaded.clear();
    }

    /// Texture of image `name`, uploading it on first use.
    pub fn get(&mut self, ctx: &Context, name: &str) -> Option<TextureId> {
        if let Some(t) = self.uploaded.get(name) {
            return Some(t.id());
        }
        let image = self.images.get(name)?;
        let size = [image.width as usize, image.height as usize];
        let color = ColorImage::from_rgba_unmultiplied(size, &image.rgba);
        let handle = ctx.load_texture(format!("overlay/{name}"), color, TextureOptions::LINEAR);
        let id = handle.id();
        self.uploaded.insert(name.to_owned(), handle);
        Some(id)
    }
}
