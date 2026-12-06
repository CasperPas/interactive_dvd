//! Render targets of the backdrop blur: two textures of the downsampled
//! backdrop size, each with its framebuffer.

use glow::HasContext;

use crate::backdrop_blur::{BackdropBlur, GlPassError};

/// A texture and the framebuffer drawing into it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Target {
    pub texture: glow::Texture,
    pub fbo: glow::Framebuffer,
}

impl BackdropBlur {
    pub(crate) fn ensure_targets(
        &mut self,
        gl: &glow::Context,
        size: [i32; 2],
    ) -> Result<(), GlPassError> {
        if self.size == size && self.targets.len() == 2 {
            return Ok(());
        }
        self.delete_targets(gl);
        for _ in 0..2 {
            // SAFETY: texture and framebuffer creation on the current context;
            // the previous bindings are restored by the caller's next draw.
            let target = unsafe {
                let texture = gl.create_texture().map_err(GlPassError::Gl)?;
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                for (name, value) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
                }
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    size[0],
                    size[1],
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                let fbo = gl.create_framebuffer().map_err(GlPassError::Gl)?;
                let previous = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(texture),
                    0,
                );
                let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
                gl.bind_framebuffer(glow::FRAMEBUFFER, previous);
                gl.bind_texture(glow::TEXTURE_2D, None);
                if status != glow::FRAMEBUFFER_COMPLETE {
                    gl.delete_framebuffer(fbo);
                    gl.delete_texture(texture);
                    return Err(GlPassError::Gl(format!(
                        "framebuffer incomplete ({status:#x})"
                    )));
                }
                Target { texture, fbo }
            };
            self.targets.push(target);
        }
        self.size = size;
        Ok(())
    }

    pub(crate) fn delete_targets(&mut self, gl: &glow::Context) {
        for t in self.targets.drain(..) {
            // SAFETY: objects of this context, deleted once.
            unsafe {
                gl.delete_framebuffer(t.fbo);
                gl.delete_texture(t.texture);
            }
        }
        self.size = [0, 0];
    }
}
