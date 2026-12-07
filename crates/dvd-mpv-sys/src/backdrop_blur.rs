//! Backdrop blur for floating controls: the part of the already drawn frame
//! (video and overlays) under a rounded rectangle is copied at half size,
//! blurred with two separable Gaussian passes, tinted and drawn back inside
//! the rectangle. Runs inside an egui paint callback on the GL thread; the
//! GPU time of each pass is measured with timer queries where available,
//! so the caller can fall back to a flat fill when the blur is too slow.

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use glow::HasContext;
use thiserror::Error;

use crate::backdrop_blur_shaders::BlurPrograms;
use crate::backdrop_blur_targets::Target;

/// The backdrop is copied at 1/DOWNSAMPLE of the framebuffer size.
const DOWNSAMPLE: i32 = 2;
/// Horizontal + vertical pass pairs; pass `i` spreads its taps `i + 1`
/// texels apart, so the blur widens quickly at a fixed cost per pass.
const ITERATIONS: usize = 4;
/// Timer queries in flight at most (results arrive a few frames later).
const MAX_PENDING_QUERIES: usize = 4;

/// Why the GL pass could not be built or run.
#[derive(Debug, Error)]
pub enum GlPassError {
    #[error("OpenGL: {0}")]
    Gl(String),
    #[error("shader: {0}")]
    Shader(String),
}

/// Where to draw, in framebuffer pixels with the origin at the bottom left
/// (as `glViewport`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlurRegion {
    /// `[x, y, width, height]` of the rounded rectangle.
    pub rect: [i32; 4],
    /// Framebuffer size.
    pub screen: [i32; 2],
    pub corner: f32,
    /// Premultiplied RGBA (0..1) laid over the blurred backdrop.
    pub tint: [f32; 4],
    /// Whole-pass opacity (0..1), for fading with the controls.
    pub opacity: f32,
}

/// GL objects of the pass; create and use on the GL thread only.
pub struct BackdropBlur {
    programs: BlurPrograms,
    vao: glow::VertexArray,
    pub(crate) targets: Vec<Target>,
    pub(crate) size: [i32; 2],
    timer_queries: bool,
    pending: VecDeque<glow::Query>,
    free: Vec<glow::Query>,
}

impl fmt::Debug for BackdropBlur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BackdropBlur")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl BackdropBlur {
    /// Builds the programs on the current context.
    pub fn new(gl: &glow::Context) -> Result<Self, GlPassError> {
        let programs = BlurPrograms::new(gl)?;
        // SAFETY: object creation on the caller's current context.
        let vao = unsafe { gl.create_vertex_array() }.map_err(GlPassError::Gl)?;
        let version = gl.version();
        // macOS stays off: glow 0.17 picks the query-result entry point by
        // testing GetQueryBufferObjectiv (GL 4.4), then calls the EXT name,
        // which a macOS GL 4.1 core context does not have, so reading a result
        // would panic. Without timer results the GPU-time fallback is inactive.
        let timer_queries = !cfg!(target_os = "macos")
            && !version.is_embedded
            && ((version.major, version.minor) >= (3, 3)
                || gl.supported_extensions().contains("GL_ARB_timer_query"));
        Ok(Self {
            programs,
            vao,
            targets: Vec::new(),
            size: [0, 0],
            timer_queries,
            pending: VecDeque::new(),
            free: Vec::new(),
        })
    }

    /// Draws the blurred backdrop into `region` of the bound framebuffer.
    /// Leaves blending, scissor and the bound program changed (egui
    /// restores its own state after a paint callback); restores the bound
    /// framebuffer.
    pub fn draw(&mut self, gl: &glow::Context, region: BlurRegion) -> Result<(), GlPassError> {
        let [x, y, w, h] = region.rect;
        let [sw, sh] = region.screen;
        // Sample a margin around the rectangle so its edges blur too.
        let margin = 48;
        let (x0, y0) = ((x - margin).max(0), (y - margin).max(0));
        let (x1, y1) = ((x + w + margin).min(sw), (y + h + margin).min(sh));
        if x1 <= x0 || y1 <= y0 || w <= 0 || h <= 0 {
            return Ok(());
        }
        let size = [
            ((x1 - x0) / DOWNSAMPLE).max(1),
            ((y1 - y0) / DOWNSAMPLE).max(1),
        ];
        self.ensure_targets(gl, size)?;
        let query = self.begin_timer(gl);
        let (a, b) = (self.targets[0], self.targets[1]);
        // SAFETY: GL calls on the caller's current context with objects owned
        // by this pass; the previously bound framebuffer is restored below.
        unsafe {
            let screen_fbo = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(self.vao));
            gl.active_texture(glow::TEXTURE0);

            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, screen_fbo);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(a.fbo));
            let [tw, th] = size;
            gl.blit_framebuffer(
                x0,
                y0,
                x1,
                y1,
                0,
                0,
                tw,
                th,
                glow::COLOR_BUFFER_BIT,
                glow::LINEAR,
            );

            gl.viewport(0, 0, tw, th);
            gl.use_program(Some(self.programs.blur));
            let tex_slot = gl.get_uniform_location(self.programs.blur, "u_tex");
            let step = gl.get_uniform_location(self.programs.blur, "u_step");
            gl.uniform_1_i32(tex_slot.as_ref(), 0);
            for i in 0..ITERATIONS {
                let spread = (i + 1) as f32;
                for (src, dst, dir) in [(a, b, [spread, 0.0]), (b, a, [0.0, spread])] {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(dst.fbo));
                    gl.bind_texture(glow::TEXTURE_2D, Some(src.texture));
                    gl.uniform_2_f32(step.as_ref(), dir[0] / tw as f32, dir[1] / th as f32);
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                }
            }

            gl.bind_framebuffer(glow::FRAMEBUFFER, screen_fbo);
            gl.viewport(x, y, w, h);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            let p = self.programs.composite;
            gl.use_program(Some(p));
            gl.bind_texture(glow::TEXTURE_2D, Some(a.texture));
            let u = |name: &str| gl.get_uniform_location(p, name);
            gl.uniform_1_i32(u("u_tex").as_ref(), 0);
            gl.uniform_2_f32(u("u_src_origin").as_ref(), x0 as f32, y0 as f32);
            gl.uniform_2_f32(u("u_src_size").as_ref(), (x1 - x0) as f32, (y1 - y0) as f32);
            let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
            gl.uniform_2_f32(u("u_rect_centre").as_ref(), x as f32 + hw, y as f32 + hh);
            gl.uniform_2_f32(u("u_rect_half").as_ref(), hw, hh);
            gl.uniform_1_f32(u("u_corner").as_ref(), region.corner.min(hw).min(hh));
            let [r, g, bl, al] = region.tint;
            gl.uniform_4_f32(u("u_tint").as_ref(), r, g, bl, al);
            gl.uniform_1_f32(u("u_opacity").as_ref(), region.opacity.clamp(0.0, 1.0));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
        }
        self.end_timer(gl, query);
        Ok(())
    }

    /// GPU times of passes whose timer results have arrived since the last
    /// call (empty without timer query support).
    pub fn take_gpu_times(&mut self, gl: &glow::Context) -> Vec<Duration> {
        let mut out = Vec::new();
        while let Some(&q) = self.pending.front() {
            // SAFETY: `q` is a query of this context whose END was issued.
            let ready = unsafe { gl.get_query_parameter_u32(q, glow::QUERY_RESULT_AVAILABLE) };
            if ready == 0 {
                break;
            }
            // SAFETY: as above; the result is available, so this does not stall.
            let ns = unsafe { gl.get_query_parameter_u64(q, glow::QUERY_RESULT) };
            out.push(Duration::from_nanos(ns));
            self.pending.pop_front();
            self.free.push(q);
        }
        out
    }

    /// Frees every GL object (call with the context current, e.g. on exit).
    pub fn destroy(mut self, gl: &glow::Context) {
        self.delete_targets(gl);
        // SAFETY: objects of this context, deleted once.
        unsafe {
            gl.delete_vertex_array(self.vao);
            for q in self.pending.drain(..).chain(self.free.drain(..)) {
                gl.delete_query(q);
            }
        }
        self.programs.delete(gl);
    }

    fn begin_timer(&mut self, gl: &glow::Context) -> Option<glow::Query> {
        if !self.timer_queries || self.pending.len() >= MAX_PENDING_QUERIES {
            return None;
        }
        let q = match self.free.pop() {
            Some(q) => q,
            // SAFETY: query creation on the current context.
            None => unsafe { gl.create_query() }.ok()?,
        };
        // SAFETY: no other TIME_ELAPSED query is active (begin/end pair here).
        unsafe { gl.begin_query(glow::TIME_ELAPSED, q) };
        Some(q)
    }

    fn end_timer(&mut self, gl: &glow::Context, query: Option<glow::Query>) {
        if let Some(q) = query {
            // SAFETY: ends the query begun in `begin_timer` this frame.
            unsafe { gl.end_query(glow::TIME_ELAPSED) };
            self.pending.push_back(q);
        }
    }
}
