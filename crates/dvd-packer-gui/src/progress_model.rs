//! The footer's four-stage progress, built from [`PackEvent`]s: Parsing,
//! Extracting overlays (VOB walk and button images), Encoding, Packing
//! (join, measure, mux, verify). Each stage has a completed fraction; the
//! running stage has an ETA and, while encoding, the live frame rate.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use dvd_transcode::{PackEvent, PackStage};

/// The four stages the footer shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FooterStage {
    Parsing,
    Extracting,
    Encoding,
    Packing,
}

impl FooterStage {
    pub const ALL: [FooterStage; 4] = [
        Self::Parsing,
        Self::Extracting,
        Self::Encoding,
        Self::Packing,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Parsing => "Parsing",
            Self::Extracting => "Extracting overlays",
            Self::Encoding => "Encoding",
            Self::Packing => "Packing",
        }
    }

    fn of(stage: PackStage) -> Self {
        match stage {
            PackStage::Parsing => Self::Parsing,
            PackStage::Extracting => Self::Extracting,
            PackStage::Encoding => Self::Encoding,
            PackStage::Measuring | PackStage::Muxing | PackStage::Verifying => Self::Packing,
        }
    }
}

/// Progress of one running pack.
#[derive(Debug, Clone, Default)]
pub struct PackProgress {
    stage: Option<FooterStage>,
    verifying: bool,
    /// Sectors done and total per extracted domain.
    extract: BTreeMap<String, (u64, u64)>,
    /// Source seconds per segment to encode, and seconds done of each.
    segments: BTreeMap<String, f64>,
    encoded: BTreeMap<String, f64>,
    /// Latest frame rate of each segment ffmpeg is working on.
    fps: BTreeMap<String, f64>,
    mux: (f64, f64),
    /// First progress report of the running stage: when and at which fraction.
    rate_origin: Option<(Instant, f64)>,
    rate_latest: Option<(Instant, f64)>,
    pub finished: bool,
}

impl PackProgress {
    /// Takes one event in; `now` is when it arrived.
    pub fn apply(&mut self, event: &PackEvent, now: Instant) {
        match event {
            PackEvent::Stage(s) => {
                let stage = FooterStage::of(*s);
                self.verifying = *s == PackStage::Verifying;
                if self.stage != Some(stage) {
                    self.stage = Some(stage);
                    self.rate_origin = None;
                    self.rate_latest = None;
                }
            }
            PackEvent::Extract {
                domain,
                sectors_done,
                sectors_total,
                ..
            } => {
                self.extract
                    .insert(domain.clone(), (*sectors_done, *sectors_total));
            }
            PackEvent::EncodePlan { segments } => {
                self.segments = segments.iter().cloned().collect();
            }
            PackEvent::SegmentResumed { segment } => {
                let total = self.segments.get(segment).copied().unwrap_or(0.0);
                self.encoded.insert(segment.clone(), total);
            }
            PackEvent::Encode {
                segment,
                done_seconds,
                fps,
                ..
            } => {
                self.encoded.insert(segment.clone(), *done_seconds);
                match fps {
                    Some(f) => self.fps.insert(segment.clone(), *f),
                    None => self.fps.remove(segment),
                };
            }
            PackEvent::SegmentFinished { segment, .. } => {
                let total = self.segments.get(segment).copied().unwrap_or(0.0);
                self.encoded.insert(segment.clone(), total);
                self.fps.remove(segment);
            }
            PackEvent::Mux {
                done_seconds,
                total_seconds,
            } => self.mux = (*done_seconds, *total_seconds),
            _ => return,
        }
        // Only work done in this run measures speed: plans, stage changes
        // and work resumed from an earlier run arrive at once.
        let measured = matches!(
            event,
            PackEvent::Extract { resumed: false, .. }
                | PackEvent::Encode { .. }
                | PackEvent::SegmentFinished { .. }
                | PackEvent::Mux { .. }
        );
        if !measured {
            return;
        }
        if let Some(stage) = self.stage {
            let f = self.fraction(stage);
            self.rate_origin.get_or_insert((now, f));
            self.rate_latest = Some((now, f));
        }
    }

    /// The stage running now.
    pub fn stage(&self) -> Option<FooterStage> {
        self.stage
    }

    /// Completed fraction (0..=1) of `stage`.
    pub fn fraction(&self, stage: FooterStage) -> f64 {
        if self.finished {
            return 1.0;
        }
        match self.stage {
            Some(s) if s > stage => return 1.0,
            Some(s) if s < stage => return 0.0,
            None => return 0.0,
            Some(_) => {}
        }
        let ratio = |done: f64, total: f64| {
            if total > 0.0 {
                (done / total).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        match stage {
            FooterStage::Parsing => 0.0,
            FooterStage::Extracting => {
                let (done, total) = self
                    .extract
                    .values()
                    .fold((0, 0), |(d, t), (a, b)| (d + a, t + b));
                ratio(done as f64, total as f64)
            }
            FooterStage::Encoding => {
                ratio(self.encoded.values().sum(), self.segments.values().sum())
            }
            FooterStage::Packing if self.verifying => 1.0,
            FooterStage::Packing => ratio(self.mux.0, self.mux.1),
        }
    }

    /// Time left in the running stage, from the progress rate since the
    /// stage's first report (work resumed from an earlier run arrives at
    /// once and is not counted as speed).
    pub fn eta(&self, now: Instant) -> Option<Duration> {
        let ((t0, f0), (_, f1)) = (self.rate_origin?, self.rate_latest?);
        let elapsed = now.duration_since(t0).as_secs_f64();
        let gained = f1 - f0;
        if gained <= 1e-6 || elapsed < 1.0 {
            return None;
        }
        let rate = gained / elapsed;
        Some(Duration::from_secs_f64(((1.0 - f1) / rate).max(0.0)))
    }

    /// Frames per second over the segments being encoded now.
    pub fn fps(&self) -> Option<f64> {
        (!self.fps.is_empty()).then(|| self.fps.values().sum())
    }
}

/// `1:02:03` or `2:03`.
pub fn format_duration(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
