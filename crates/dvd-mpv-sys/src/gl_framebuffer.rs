//! The framebuffer a paint callback is expected to draw into.
//!
//! eframe binds its render target before it runs egui paint callbacks:
//! today the window's default framebuffer (0), but an off-screen target if
//! it ever paints into one. The video is rendered into whatever is bound
//! there, and the backdrop blur reads from the same binding, so both always
//! work on the frame egui is drawing.

use glow::HasContext;

/// Name of the framebuffer currently bound for drawing on `gl` (0: the
/// default framebuffer), in the form mpv's render API takes.
pub fn bound_draw_framebuffer(gl: &glow::Context) -> i32 {
    // SAFETY: a plain state query on the caller's current context (paint
    // callbacks run on the GL thread with eframe's context current).
    let bound = unsafe { gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING) };
    bound.map_or(0, |f| i32::try_from(f.0.get()).unwrap_or(0))
}
