//! When the floating controls (pill and title bar) are shown: after any
//! pointer, key or scroll activity, until the pointer has been idle for
//! [`IDLE_HIDE`]. They stay while the pointer is over them, while one of
//! their menus is open, and while no file is open.

use std::time::{Duration, Instant};

/// Pointer inactivity after which the controls fade out.
pub const IDLE_HIDE: Duration = Duration::from_millis(2500);

/// What keeps the controls on screen regardless of activity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Holds {
    pub pointer_over_controls: bool,
    pub menu_open: bool,
    pub no_file: bool,
}

impl Holds {
    fn any(self) -> bool {
        self.pointer_over_controls || self.menu_open || self.no_file
    }
}

/// A visibility change, for the log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FadeChange {
    Shown,
    /// Hidden after this much inactivity.
    Hidden(Duration),
}

/// Fade state machine.
#[derive(Debug, Clone)]
pub struct OscFade {
    last_activity: Instant,
    visible: bool,
}

impl OscFade {
    /// Starts visible, as if the user had just moved the pointer.
    pub fn new(now: Instant) -> Self {
        Self {
            last_activity: now,
            visible: true,
        }
    }

    /// Pointer moved, a key was pressed, the wheel turned.
    pub fn activity(&mut self, now: Instant) {
        self.last_activity = now;
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Re-evaluates visibility at `now`; returns the change, if any.
    pub fn update(&mut self, now: Instant, holds: Holds) -> Option<FadeChange> {
        let idle = now.saturating_duration_since(self.last_activity);
        let visible = holds.any() || idle < IDLE_HIDE;
        if visible == self.visible {
            return None;
        }
        self.visible = visible;
        Some(if visible {
            FadeChange::Shown
        } else {
            FadeChange::Hidden(idle)
        })
    }

    /// When visibility may next change without new input (for a repaint).
    pub fn next_deadline(&self, holds: Holds) -> Option<Instant> {
        (self.visible && !holds.any()).then_some(self.last_activity + IDLE_HIDE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_after_idle_and_returns_on_activity() {
        let t0 = Instant::now();
        let mut f = OscFade::new(t0);
        let free = Holds::default();
        assert_eq!(f.update(t0 + Duration::from_millis(2499), free), None);
        assert!(matches!(
            f.update(t0 + IDLE_HIDE, free),
            Some(FadeChange::Hidden(_))
        ));
        assert!(!f.visible());
        f.activity(t0 + Duration::from_secs(4));
        assert_eq!(
            f.update(t0 + Duration::from_secs(4), free),
            Some(FadeChange::Shown)
        );
    }

    #[test]
    fn holds_keep_the_controls() {
        let t0 = Instant::now();
        let mut f = OscFade::new(t0);
        let held = Holds {
            menu_open: true,
            ..Holds::default()
        };
        assert_eq!(f.update(t0 + Duration::from_secs(10), held), None);
        assert!(f.visible());
        assert_eq!(f.next_deadline(held), None);
    }
}
