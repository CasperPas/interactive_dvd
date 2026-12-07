//! Time-driven parts of the runtime: mpv position and end-of-cell events,
//! button sets by cell time, stills, the navigation timer, counters.

use std::time::{Duration, Instant};

use dvd_core::vm::registers::sprm;
use dvd_core::vm::{Event, Playback};

use super::cell_clock::{CellSpan, EARLY_EOF};
use super::runtime::DvdRuntime;
use crate::mpv::{MpvPlayer, PlayerEvent};
use crate::plog;

impl DvdRuntime {
    /// Reacts to one mpv event.
    pub fn on_player_event(&mut self, event: &PlayerEvent, mpv: &MpvPlayer) {
        match event {
            PlayerEvent::TimePos(Some(t)) => {
                if self.clock.on_time(*t) {
                    plog!("cell", "played through into the next cell at {t:.3}");
                    self.cell_ended(mpv, false);
                    return;
                }
                if let Some(rel) = self.clock.relative() {
                    self.vm.set_cell_offset((rel * 1000.0).round() as u32);
                    self.update_button_set(rel, mpv);
                }
            }
            PlayerEvent::PlaybackRestart => {
                self.clock.on_restart();
                self.on_playback_restart(mpv);
                self.check_eof(mpv);
            }
            PlayerEvent::EofReached(true) | PlayerEvent::Paused(true) => self.check_eof(mpv),
            _ => {}
        }
    }

    /// A seek completed: issue the seek held back meanwhile, else apply the
    /// track selection it deferred and resume playback of the cell it
    /// started (not while the VM holds a still).
    fn on_playback_restart(&mut self, mpv: &MpvPlayer) {
        self.seek_in_flight = false;
        if let Some(to) = self.seek_queued.take() {
            self.issue_seek(to, mpv);
            return;
        }
        if std::mem::take(&mut self.tracks_pending) {
            self.apply_tracks(mpv);
        }
        if std::mem::take(&mut self.resume_after_seek) && self.vm.state().playback == Playback::Cell
        {
            mpv.set_pause(false);
        }
    }

    /// Ends the cell if mpv stopped at its end.
    fn check_eof(&mut self, mpv: &MpvPlayer) {
        if self.vm.state().playback != Playback::Cell && !self.detached {
            return;
        }
        if self.clock.on_eof(mpv.eof_reached(), mpv.time_pos()) {
            match self.clock.remaining().filter(|&r| r > EARLY_EOF) {
                Some(rest) => {
                    plog!(
                        "cell",
                        "video ends {rest:.3} s before the cell end; holding the frame"
                    );
                    self.held_end = Some(Instant::now() + Duration::from_secs_f64(rest));
                }
                None => self.cell_ended(mpv, true),
            }
        }
    }

    /// The cell ended: log it, screenshot the held frame when asked, tell
    /// the VM (unless the cell was played outside it).
    fn cell_ended(&mut self, mpv: &MpvPlayer, stopped: bool) {
        self.stats.cell_ends += 1;
        let n = self.stats.cell_ends;
        let span = self.clock.current().cloned();
        let (cell, end) = span
            .as_ref()
            .map_or(("?", 0.0), |s| (s.cell_ref.as_str(), s.end));
        let time = mpv.time_pos().unwrap_or(f64::NAN);
        plog!(
            "cell-end",
            "#{n} {cell} end={end:.3} stop={} time-pos={time:.6}",
            if stopped { "eof" } else { "through" }
        );
        if let (true, Some(dir), Some(span)) = (stopped, &self.cell_end_dir, &span) {
            let path = dir.join(format!("{n:04}-{}.png", span.cell_ref.replace('/', "_")));
            match mpv.screenshot_video(&path) {
                Ok(()) => plog!("cell-end", "#{n} screenshot {}", path.display()),
                Err(e) => plog!("cell-end", "#{n} screenshot failed: {e}"),
            }
        }
        if !self.detached {
            self.feed(Event::CellEnd, mpv);
        }
    }

    /// Shows the button set whose range holds `rel` seconds of the cell,
    /// or ends the highlight when the shown set's range is over.
    fn update_button_set(&mut self, rel: f64, mpv: &MpvPlayer) {
        let (Some(span), Playback::Cell) = (self.clock.current(), self.vm.state().playback) else {
            return;
        };
        if self.detached {
            return;
        }
        let sets = &self.manifest.button_sets;
        let covering = (0..sets.len())
            .filter(|&i| {
                sets[i].cell_ref == span.cell_ref && rel >= sets[i].from && rel < sets[i].to
            })
            .min_by(|&a, &b| sets[a].from.total_cmp(&sets[b].from));
        let shown = self.vm.state().buttons;
        let shown_over =
            shown.is_some_and(|i| sets[i].cell_ref == span.cell_ref && rel >= sets[i].to);
        match covering {
            Some(i) if shown != Some(i) => self.feed(Event::ButtonSetChanged(Some(i)), mpv),
            None if shown_over => self.feed(Event::ButtonSetChanged(None), mpv),
            _ => {}
        }
    }

    /// Arms or clears the navigation timer from SPRM 9 (seconds).
    pub(super) fn update_nav_timer(&mut self) {
        let value = self.vm.state().registers.sprm(sprm::NAV_TIMER);
        match self.nav_timer {
            _ if value == 0 => self.nav_timer = None,
            Some((armed, _)) if armed == value => {}
            _ => {
                plog!("timer", "navigation timer {value} s");
                self.nav_timer = Some((
                    value,
                    Instant::now() + Duration::from_secs(u64::from(value)),
                ));
            }
        }
    }

    /// Runs due timers; returns the next time something is due.
    pub fn tick(&mut self, now: Instant, mpv: &MpvPlayer) -> Option<Instant> {
        if self.activation_due.is_some_and(|d| now >= d) {
            self.activation_due = None;
            self.feed(Event::ButtonActivate, mpv);
        }
        if self.held_end.is_some_and(|d| now >= d) {
            self.held_end = None;
            self.cell_ended(mpv, true);
        }
        if self.still_deadline.is_some_and(|d| now >= d) {
            self.still_deadline = None;
            plog!("still", "timed out");
            self.feed(Event::StillEnd, mpv);
        }
        if self.nav_timer.is_some_and(|(_, d)| now >= d) {
            self.nav_timer = None;
            self.feed(Event::NavTimerExpired, mpv);
        }
        // Counter-mode GPRMs count seconds of playback.
        let playing = self.vm.state().playback == Playback::Cell && !mpv.paused();
        // Fallback for a missed `eof-reached` change (very short cells).
        if playing {
            self.check_eof(mpv);
        }
        if let (Some(last), true) = (self.last_tick, playing) {
            self.counter_carry += now.saturating_duration_since(last);
            let whole = self.counter_carry.as_secs();
            if whole > 0 {
                self.vm.advance_time(whole as u32);
                self.counter_carry -= Duration::from_secs(whole);
            }
        }
        self.last_tick = Some(now);
        let second = playing.then(|| now + Duration::from_millis(250));
        [
            self.activation_due,
            self.held_end,
            self.still_deadline,
            self.nav_timer.map(|(_, d)| d),
            second,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Script helper: seeks to `lead` seconds before the playing cell's end
    /// (if it is longer than that), so waiting for its end takes little time.
    pub fn skip_to_cell_tail(&mut self, lead: f64, mpv: &MpvPlayer) {
        let Some(span) = self.clock.current().cloned() else {
            return;
        };
        let target = span.end - lead;
        let here = self.clock.relative().map_or(span.start, |r| span.start + r);
        if target > here + 0.5 {
            plog!(
                "script",
                "skipping to {target:.3} ({:.3} s before the end of {})",
                lead,
                span.cell_ref
            );
            self.clock.on_seek();
            self.issue_seek(target, mpv);
            mpv.set_pause(false);
        }
    }

    /// Cell-end check outside navigation: plays the last `lead` seconds of
    /// timeline unit `cell_ref` and stops at its end (screenshot if enabled).
    pub fn probe_cell(&mut self, cell_ref: &str, lead: f64, mpv: &MpvPlayer) -> bool {
        let Some(r) = self.manifest.timeline.get(cell_ref) else {
            return false;
        };
        let span = CellSpan {
            cell_ref: cell_ref.to_owned(),
            start: r.start,
            end: r.end,
        };
        let offset = (span.end - span.start - lead).max(0.0);
        self.detached = true;
        self.overlay = Default::default();
        let start = self.clock.begin(span, offset);
        let _ = self.clock.set_play_through(None);
        if let super::cell_clock::CellStart::Seek { to, stop_at } = start {
            self.set_end(Some(stop_at), mpv);
            self.issue_seek(to, mpv);
            mpv.set_pause(false);
        }
        true
    }
}
