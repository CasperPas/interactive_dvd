//! mpv's video in eframe's OpenGL context.
//!
//! eframe owns the window, the GL context and every GL call. mpv's render
//! context is created on that context (with eframe's GL function resolver)
//! and kept in a thread-local, because it may only be used on the GL
//! thread. Each frame, a paint callback renders the current video frame
//! into the framebuffer eframe has bound (the window's) before egui draws
//! the overlay and HUD.

use std::cell::RefCell;
use std::ffi::{CStr, c_void};
use std::sync::Arc;

use dvd_mpv_sys::{MpvError, RenderContext, bound_draw_framebuffer};
use eframe::{egui, egui_glow};

use crate::mpv::MpvPlayer;
use crate::plog;

/// GL function resolver handed out by eframe.
pub type GlResolver = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

thread_local! {
    static RENDERER: RefCell<Option<RenderContext>> = const { RefCell::new(None) };
}

/// Creates mpv's render context on the current GL context (call on the GL
/// thread, during app creation). New frames request an egui repaint.
pub fn install_renderer(
    mpv: &MpvPlayer,
    resolve: GlResolver,
    repaint: egui::Context,
) -> Result<(), MpvError> {
    let mut ctx = RenderContext::new_opengl(
        Arc::clone(mpv.core()),
        Box::new(move |name: &CStr| resolve(name)),
    )?;
    ctx.set_update_callback(move || repaint.request_repaint())?;
    RENDERER.with(|r| *r.borrow_mut() = Some(ctx));
    Ok(())
}

/// Frees the render context; call while the GL context is still current
/// (eframe's `on_exit`).
pub fn release_renderer() {
    RENDERER.with(|r| drop(r.borrow_mut().take()));
}

/// A paint callback that draws the video over `rect` (the whole window).
pub fn video_paint_callback(rect: egui::Rect) -> egui::PaintCallback {
    let callback = egui_glow::CallbackFn::new(|info, painter| {
        let [w, h] = info.screen_size_px;
        render_video(bound_draw_framebuffer(painter.gl()), w as i32, h as i32);
    });
    egui::PaintCallback {
        rect,
        callback: Arc::new(callback),
    }
}

/// Renders mpv's current frame into framebuffer `fbo`: the one eframe has
/// bound for this paint (the window's default framebuffer today), the same
/// one the backdrop blur reads back.
fn render_video(fbo: i32, width: i32, height: i32) {
    RENDERER.with(|r| {
        if let Some(ctx) = r.borrow().as_ref() {
            ctx.update();
            if let Err(e) = ctx.render(fbo, width, height, true) {
                plog!("render", "{e}");
            }
        }
    });
}
