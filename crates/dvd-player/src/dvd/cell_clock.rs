//! The playing cell on the file timeline: where to seek, where mpv must
//! stop, cell-relative time, and when the cell has ended.
//!
//! Stop mechanism (measured on real packs): mpv runs with `keep-open=yes`
//! and its `end` property set to the cell end minus half a millisecond; it
//! pauses on the cell's last frame and reports `eof-reached`. When the next
//! cell follows on the timeline and the VM will go straight to it ("play
//! through"), `end` moves to that cell's stop instead, and the cell end is
//! the moment the time reaches the next cell's first frame.

/// Margin below a cell end at which mpv is told to stop: timeline values are
/// whole milliseconds and the next cell's first frame starts exactly at the
/// end, so stopping at the end itself sometimes shows that frame.
pub const END_MARGIN: f64 = 0.0005;
/// mpv stopping further than this before the cell end means the cell's
/// video ends early (menu cells often hold one frame for the whole cell):
/// the frame is held for the rest of the cell before the cell ends.
pub const EARLY_EOF: f64 = 0.1;
/// Two cells are adjacent when one starts within this of the other's end.
pub const ADJACENT_TOLERANCE: f64 = 0.0015;

/// A cell's range on the output timeline, in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct CellSpan {
    pub cell_ref: String,
    pub start: f64,
    pub end: f64,
}

impl CellSpan {
    /// The value for mpv's `end` property.
    pub fn stop_time(&self) -> f64 {
        (self.end - END_MARGIN).max(self.start)
    }

    /// True when `self` starts where `prev` ends.
    pub fn follows(&self, prev: &CellSpan) -> bool {
        (self.start - prev.end).abs() <= ADJACENT_TOLERANCE
    }

    /// Domain id from the unit key (`vts2t/v1c3` -> `vts2t`).
    pub fn domain(&self) -> &str {
        self.cell_ref.split('/').next().unwrap_or("")
    }
}

/// What to tell mpv when a cell starts.
#[derive(Debug, Clone, PartialEq)]
pub enum CellStart {
    /// Seek exactly to `to`, stop at `stop_at`, unpause.
    Seek { to: f64, stop_at: f64 },
    /// Already playing into this cell (play through): only move the stop.
    Continue { stop_at: f64 },
}

/// Tracks the playing cell.
#[derive(Debug, Clone, Default)]
pub struct CellClock {
    current: Option<CellSpan>,
    /// The next cell mpv plays into without stopping, if armed.
    play_through: Option<CellSpan>,
    /// A seek was issued and mpv has not restarted playback yet.
    awaiting_restart: bool,
    ended: bool,
    position: f64,
}

impl CellClock {
    pub fn current(&self) -> Option<&CellSpan> {
        self.current.as_ref()
    }

    pub fn ended(&self) -> bool {
        self.ended
    }

    pub fn awaiting_restart(&self) -> bool {
        self.awaiting_restart
    }

    pub fn play_through(&self) -> Option<&CellSpan> {
        self.play_through.as_ref()
    }

    /// Starts `span` at `offset` seconds into it.
    pub fn begin(&mut self, span: CellSpan, offset: f64) -> CellStart {
        let armed = self.play_through.take();
        // Continue only when the time really crossed into `span`; a jump to
        // the armed cell from mid-cell (next chapter) must seek.
        let crossed = self.ended && armed.is_some();
        let stop_at = span.stop_time();
        self.ended = false;
        if offset == 0.0 && crossed && armed.as_ref() == Some(&span) {
            self.current = Some(span);
            return CellStart::Continue { stop_at };
        }
        let to = (span.start + offset.max(0.0)).min(stop_at);
        self.current = Some(span);
        self.awaiting_restart = true;
        CellStart::Seek { to, stop_at }
    }

    /// Arms playing through into `next` when it follows the current cell;
    /// returns the stop time mpv must use now.
    pub fn set_play_through(&mut self, next: Option<CellSpan>) -> Option<f64> {
        let current = self.current.as_ref()?;
        self.play_through = next.filter(|n| n.follows(current));
        Some(self.play_through.as_ref().unwrap_or(current).stop_time())
    }

    /// A seek issued for the current cell completed.
    pub fn on_restart(&mut self) {
        self.awaiting_restart = false;
    }

    /// A user or script seek inside the current cell was issued.
    pub fn on_seek(&mut self) {
        self.awaiting_restart = true;
    }

    /// New playback position. Returns true once when playing through
    /// reached the next cell's first frame (the current cell ended).
    pub fn on_time(&mut self, time: f64) -> bool {
        if self.awaiting_restart {
            return false;
        }
        self.position = time;
        match (&self.current, &self.play_through) {
            (Some(c), Some(_)) if !self.ended && time >= c.end - END_MARGIN => {
                self.ended = true;
                true
            }
            _ => false,
        }
    }

    /// mpv reports end of file (`eof-reached`) at `time`. Returns true once
    /// when that is the stop of the current cell.
    pub fn on_eof(&mut self, eof: bool, time: Option<f64>) -> bool {
        if let Some(t) = time.filter(|_| !self.awaiting_restart) {
            self.position = t;
        }
        let Some(c) = &self.current else { return false };
        let in_cell = self.position >= c.start - END_MARGIN;
        if !eof || self.ended || self.awaiting_restart || self.play_through.is_some() || !in_cell {
            return false;
        }
        self.ended = true;
        true
    }

    /// Seconds from the position to the current cell's stop.
    pub fn remaining(&self) -> Option<f64> {
        Some((self.current.as_ref()?.stop_time() - self.position).max(0.0))
    }

    /// Seconds into the current cell, if a cell plays and the time is known.
    pub fn relative(&self) -> Option<f64> {
        let c = self.current.as_ref()?;
        if self.awaiting_restart {
            return None;
        }
        Some((self.position - c.start).clamp(0.0, c.end - c.start))
    }

    /// Forgets the cell (stop, new file).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(cell_ref: &str, start: f64, end: f64) -> CellSpan {
        CellSpan {
            cell_ref: cell_ref.to_owned(),
            start,
            end,
        }
    }

    #[test]
    fn a_seeked_cell_awaits_its_restart_and_track_switches_wait_for_it() {
        let mut clock = CellClock::default();
        let start = clock.begin(span("vts1t/v1c1", 0.0, 10.0), 0.0);
        assert!(matches!(start, CellStart::Seek { .. }));
        assert!(clock.awaiting_restart());
        clock.on_restart();
        assert!(!clock.awaiting_restart());
    }

    #[test]
    fn a_play_through_start_does_not_await_a_restart() {
        let mut clock = CellClock::default();
        clock.begin(span("vts1t/v1c1", 0.0, 10.0), 0.0);
        clock.on_restart();
        assert_eq!(
            clock.set_play_through(Some(span("vts1t/v1c2", 10.0, 20.0))),
            Some(20.0 - END_MARGIN)
        );
        assert!(clock.on_time(10.0));
        let start = clock.begin(span("vts1t/v1c2", 10.0, 20.0), 0.0);
        assert!(matches!(start, CellStart::Continue { .. }));
        assert!(!clock.awaiting_restart());
    }

    #[test]
    fn clearing_the_clock_forgets_a_pending_restart() {
        let mut clock = CellClock::default();
        clock.begin(span("vts1t/v1c1", 0.0, 10.0), 0.0);
        clock.clear();
        assert!(!clock.awaiting_restart());
    }
}
