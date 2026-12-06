//! Frame timing for the "holds the display refresh rate" check: the
//! interval between frame starts (vsync-paced while repainting
//! continuously) and the CPU time the player spends building each frame.
//! A measurement repaints every frame for a set time, then logs both
//! distributions together with the blur pass's GPU times.

use std::time::{Duration, Instant};

use crate::script::Completion;
use crate::ui::backdrop_blur::{median, ms};

/// Collects timings while a measurement runs.
#[derive(Debug, Default)]
pub struct FrameStats {
    until: Option<Instant>,
    done: Option<Completion>,
    last_start: Option<Instant>,
    frame_start: Option<Instant>,
    intervals: Vec<Duration>,
    cpu: Vec<Duration>,
}

impl FrameStats {
    /// Starts measuring for `duration`; `done` is completed at the end.
    pub fn start(&mut self, now: Instant, duration: Duration, done: Completion) {
        *self = Self {
            until: Some(now + duration),
            done: Some(done),
            ..Self::default()
        };
    }

    /// True while measuring (the app then repaints every frame).
    pub fn measuring(&self) -> bool {
        self.until.is_some()
    }

    pub fn frame_begin(&mut self, now: Instant) {
        if !self.measuring() {
            return;
        }
        if let Some(prev) = self.last_start {
            self.intervals.push(now - prev);
        }
        self.last_start = Some(now);
        self.frame_start = Some(now);
    }

    /// Ends a frame; returns the report when the measurement is over.
    pub fn frame_end(&mut self, now: Instant, gpu: &[Duration], blurring: bool) -> Option<String> {
        if let Some(start) = self.frame_start.take() {
            self.cpu.push(now - start);
        }
        let until = self.until?;
        if now < until {
            return None;
        }
        let report = format!(
            "{} frame(s); interval {}; ui cpu {}; blur gpu {} ({})",
            self.intervals.len() + 1,
            summary(&self.intervals),
            summary(&self.cpu),
            if gpu.is_empty() {
                "no samples".to_owned()
            } else {
                summary(gpu)
            },
            if blurring { "blur on" } else { "flat fill" }
        );
        if let Some(done) = self.done.take()
            && let Ok(mut slot) = done.lock()
        {
            *slot = Some(Ok(()));
        }
        self.until = None;
        Some(report)
    }
}

/// `mean / p50 / p95 / max` in milliseconds.
fn summary(samples: &[Duration]) -> String {
    if samples.is_empty() {
        return "-".to_owned();
    }
    let mut s = samples.to_vec();
    s.sort();
    let mean = s.iter().sum::<Duration>() / s.len() as u32;
    let p95 = s[((s.len() as f64 * 0.95) as usize).min(s.len() - 1)];
    format!(
        "mean {:.2} / p50 {:.2} / p95 {:.2} / max {:.2} ms",
        ms(mean),
        ms(median(&s)),
        ms(p95),
        ms(*s.last().expect("non-empty"))
    )
}
