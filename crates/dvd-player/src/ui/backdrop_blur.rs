//! The backdrop of the floating controls: blurred video (a GL pass from
//! `dvd-mpv-sys`, run in an egui paint callback) or a flat translucent fill.
//! In `auto` mode the GPU time of the blur is measured with timer queries
//! and the flat fill takes over when the blur is too slow or cannot run.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use clap::ValueEnum;
use dvd_mpv_sys::{BackdropBlur, BlurRegion};
use dvd_ui_theme::{colour, radius};
use eframe::egui::{self, Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind};
use eframe::egui_glow;

use crate::plog;

/// How the controls' backdrop is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BackdropMode {
    /// Blur, falling back to the flat fill when it is measured too slow.
    Auto,
    Blur,
    Flat,
}

/// Median GPU time of the blur above which `auto` falls back to flat.
pub const BLUR_BUDGET: Duration = Duration::from_micros(1500);
/// Blur passes measured before `auto` decides.
const SAMPLES_TO_DECIDE: usize = 30;

thread_local! {
    /// The GL pass: `None` until first used, `Some(None)` if it failed.
    static PASS: RefCell<Option<Option<BackdropBlur>>> = const { RefCell::new(None) };
    /// GPU times read back from finished timer queries.
    static GPU_TIMES: RefCell<Vec<Duration>> = const { RefCell::new(Vec::new()) };
}

/// Mode, decision and measurements.
#[derive(Debug)]
pub struct Backdrop {
    mode: BackdropMode,
    /// `auto` fell back to flat (or the pass failed).
    fallen_back: bool,
    /// GPU times gathered for the `auto` decision.
    samples: Vec<Duration>,
    decided: bool,
}

impl Backdrop {
    pub fn new(mode: BackdropMode) -> Self {
        Self {
            mode,
            fallen_back: false,
            samples: Vec::new(),
            decided: mode != BackdropMode::Auto,
        }
    }

    pub fn set_mode(&mut self, mode: BackdropMode) {
        plog!("backdrop", "mode {mode:?}");
        *self = Self::new(mode);
    }

    /// True when the blur is drawn.
    pub fn blurring(&self) -> bool {
        self.mode != BackdropMode::Flat && !self.fallen_back && !pass_failed()
    }

    /// Collects GPU times and, in `auto`, decides once enough are in;
    /// returns the times that arrived.
    pub fn collect(&mut self) -> Vec<Duration> {
        let new = GPU_TIMES.with_borrow_mut(std::mem::take);
        if !self.decided {
            self.samples.extend(&new);
        }
        if pass_failed() && !self.fallen_back && self.mode != BackdropMode::Flat {
            self.fallen_back = true;
            plog!("backdrop", "blur pass unavailable; using the flat fill");
        }
        if self.decided || self.samples.len() < SAMPLES_TO_DECIDE {
            return new;
        }
        self.decided = true;
        let median = median(&self.samples);
        if median > BLUR_BUDGET {
            self.fallen_back = true;
            plog!(
                "backdrop",
                "blur median {:.3} ms over {} frame(s) exceeds {:.1} ms; using the flat fill",
                ms(median),
                self.samples.len(),
                ms(BLUR_BUDGET)
            );
        } else {
            plog!(
                "backdrop",
                "blur median {:.3} ms over {} frame(s); keeping the blur",
                ms(median),
                self.samples.len()
            );
        }
        new
    }

    /// Paints the backdrop of the controls at `rect` (in points).
    pub fn paint(&self, painter: &Painter, rect: Rect, opacity: f32) {
        let corner = CornerRadius::same(radius::PILL);
        if self.blurring() {
            painter.add(blur_callback(rect, opacity));
        } else {
            painter.rect_filled(rect, corner, colour::GLASS_FLAT.gamma_multiply(opacity));
        }
        let edge = Stroke::new(1.0, colour::GLASS_STROKE.gamma_multiply(opacity));
        painter.rect_stroke(rect, corner, edge, StrokeKind::Inside);
    }
}

fn pass_failed() -> bool {
    PASS.with_borrow(|p| matches!(p, Some(None)))
}

pub fn median(samples: &[Duration]) -> Duration {
    let mut s = samples.to_vec();
    s.sort();
    s.get(s.len() / 2).copied().unwrap_or_default()
}

pub fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn premultiplied(c: Color32) -> [f32; 4] {
    let [r, g, b, a] = c.to_array();
    [r, g, b, a].map(|v| f32::from(v) / 255.0)
}

/// A paint callback running the blur pass over `rect`.
fn blur_callback(rect: Rect, opacity: f32) -> egui::PaintCallback {
    let callback = egui_glow::CallbackFn::new(move |info, painter| {
        let gl: &Arc<eframe::glow::Context> = painter.gl();
        let vp = info.viewport_in_pixels();
        let [sw, sh] = info.screen_size_px;
        let region = BlurRegion {
            rect: [vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px],
            screen: [sw as i32, sh as i32],
            corner: f32::from(radius::PILL) * info.pixels_per_point,
            tint: premultiplied(colour::GLASS_TINT),
            opacity,
        };
        PASS.with_borrow_mut(|slot| {
            let pass = slot.get_or_insert_with(|| match BackdropBlur::new(gl) {
                Ok(p) => Some(p),
                Err(e) => {
                    plog!("backdrop", "cannot build the blur pass: {e}");
                    None
                }
            });
            if let Some(p) = pass {
                if let Err(e) = p.draw(gl, region) {
                    plog!("backdrop", "blur pass failed: {e}");
                    if let Some(p) = slot.take().flatten() {
                        p.destroy(gl);
                    }
                    *slot = Some(None);
                    return;
                }
                let times = p.take_gpu_times(gl);
                GPU_TIMES.with_borrow_mut(|t| t.extend(times));
            }
        });
    });
    egui::PaintCallback {
        rect,
        callback: Arc::new(callback),
    }
}

/// Frees the GL objects (eframe's `on_exit`, context still current).
pub fn release(gl: Option<&eframe::glow::Context>) {
    let pass = PASS.with_borrow_mut(Option::take).flatten();
    if let (Some(p), Some(gl)) = (pass, gl) {
        p.destroy(gl);
    }
}
