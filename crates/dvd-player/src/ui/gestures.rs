//! Scroll wheel and trackpad over the video: vertical scrolling changes the
//! volume, horizontal scrolling (or Shift + wheel) scrubs. Trackpads send
//! many small deltas, so scrubbing accumulates and seeks at most every
//! [`SCRUB_INTERVAL`]; while a DVD menu is active scrubbing is locked and
//! the deltas are dropped.

use std::time::{Duration, Instant};

use crate::input::PlayerCommand;

/// Trackpad points that count as one wheel notch.
pub const POINTS_PER_LINE: f32 = 40.0;
/// Volume change per wheel notch, percentage points.
pub const VOLUME_PER_LINE: f64 = 5.0;
/// Seek per horizontal wheel notch, seconds.
pub const SCRUB_PER_LINE: f64 = 5.0;
/// Shortest time between two scrub seeks.
pub const SCRUB_INTERVAL: Duration = Duration::from_millis(80);
/// Smallest accumulated scrub that is sent as a seek, seconds.
const SCRUB_MIN: f64 = 0.5;

/// One scroll event in wheel notches (lines): `x` > 0 when the content
/// would move right, `y` > 0 when it would move down (wheel turned up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scroll {
    pub x: f32,
    pub y: f32,
    /// Shift held: a vertical wheel scrubs instead.
    pub shift: bool,
}

/// What a scroll produced.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GestureOutput {
    pub commands: Vec<PlayerCommand>,
    /// Horizontal input arrived while scrubbing was locked.
    pub scrub_refused: bool,
}

/// Accumulates scroll input between seeks.
#[derive(Debug, Clone, Default)]
pub struct Gestures {
    scrub_pending: f64,
    last_scrub: Option<Instant>,
}

impl Gestures {
    /// Maps one scroll event; `scrub_allowed` is false while a menu is active.
    pub fn on_scroll(&mut self, s: Scroll, now: Instant, scrub_allowed: bool) -> GestureOutput {
        let (mut x, mut y) = (s.x, s.y);
        if s.shift && x == 0.0 {
            (x, y) = (y, 0.0);
        }
        let mut out = GestureOutput::default();
        // A diagonal trackpad swipe acts on its dominant axis only.
        if y.abs() >= x.abs() && y != 0.0 {
            out.commands
                .push(PlayerCommand::VolumeBy(f64::from(y) * VOLUME_PER_LINE));
            return out;
        }
        if x == 0.0 {
            return out;
        }
        if !scrub_allowed {
            self.scrub_pending = 0.0;
            out.scrub_refused = true;
            return out;
        }
        // Content moving left reads as time moving forward.
        self.scrub_pending -= f64::from(x) * SCRUB_PER_LINE;
        out.commands.extend(self.flush(now));
        out
    }

    /// Sends the accumulated scrub when the interval has passed (call each
    /// frame so the tail of a swipe is not lost).
    pub fn flush(&mut self, now: Instant) -> Option<PlayerCommand> {
        let due = self
            .last_scrub
            .is_none_or(|t| now.duration_since(t) >= SCRUB_INTERVAL);
        if !due || self.scrub_pending.abs() < SCRUB_MIN {
            return None;
        }
        let seconds = std::mem::take(&mut self.scrub_pending);
        self.last_scrub = Some(now);
        Some(PlayerCommand::SeekBy(seconds))
    }

    /// True while a scrub waits for its interval.
    pub fn pending(&self) -> bool {
        self.scrub_pending.abs() >= SCRUB_MIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll(x: f32, y: f32) -> Scroll {
        Scroll { x, y, shift: false }
    }

    #[test]
    fn vertical_changes_volume() {
        let mut g = Gestures::default();
        let out = g.on_scroll(scroll(0.0, 1.0), Instant::now(), true);
        assert_eq!(out.commands, vec![PlayerCommand::VolumeBy(5.0)]);
    }

    #[test]
    fn horizontal_scrubs_and_is_throttled() {
        let t0 = Instant::now();
        let mut g = Gestures::default();
        let out = g.on_scroll(scroll(-1.0, 0.0), t0, true);
        assert_eq!(out.commands, vec![PlayerCommand::SeekBy(5.0)]);
        let out = g.on_scroll(scroll(-1.0, 0.0), t0 + Duration::from_millis(10), true);
        assert!(out.commands.is_empty());
        assert_eq!(
            g.flush(t0 + SCRUB_INTERVAL),
            Some(PlayerCommand::SeekBy(5.0))
        );
    }

    #[test]
    fn shift_wheel_scrubs_and_menus_lock_scrubbing() {
        let mut g = Gestures::default();
        let shifted = Scroll {
            x: 0.0,
            y: 1.0,
            shift: true,
        };
        let out = g.on_scroll(shifted, Instant::now(), false);
        assert!(out.commands.is_empty());
        assert!(out.scrub_refused);
        assert!(!g.pending());
    }
}
