//! User operations on the runtime: activation with its highlight, stream
//! and angle cycling, seeking, pause, and the HUD status.

use std::time::{Duration, Instant};

use dvd_core::vm::registers::sprm;
use dvd_core::vm::user_operations::uop;
use dvd_core::vm::{Event, Playback};

use super::runtime::{DvdRuntime, RuntimeStatus};
use super::seek_guard::{self, SeekRefusal};
use crate::mpv::MpvPlayer;
use crate::plog;

/// How long the activated-button image shows before its command runs.
pub const ACTIVATION_FLASH: Duration = Duration::from_millis(250);

impl DvdRuntime {
    /// Any VM user event (menus, chapters, arrows, button numbers).
    pub fn user_event(&mut self, event: Event, mpv: &MpvPlayer) {
        self.feed(event, mpv);
    }

    /// Enter / click: shows the activated image briefly, then activates.
    /// Without a valid button (for example a still without buttons) the
    /// event goes to the VM at once.
    pub fn activate(&mut self, mpv: &MpvPlayer) {
        let selected = self.overlay.selected;
        let valid = self
            .overlay
            .set
            .and_then(|i| self.manifest.button_sets.get(i))
            .is_some_and(|s| selected >= 1 && usize::from(selected) <= s.buttons.len());
        if !valid {
            self.feed(Event::ButtonActivate, mpv);
        } else if self.activation_due.is_none() && !self.prohibited(uop::BUTTON) {
            self.overlay.activated = true;
            self.activation_due = Some(Instant::now() + ACTIVATION_FLASH);
        }
    }

    /// True while an activation waits for its highlight to finish.
    pub fn activation_pending(&self) -> bool {
        self.activation_due.is_some()
    }

    fn prohibited(&self, bit: u32) -> bool {
        self.current_pgc().is_some_and(|p| p.uops & (1 << bit) != 0)
    }

    fn current_pgc(&self) -> Option<&dvd_core::manifest::Pgc> {
        self.manifest.pgcs.get(&self.vm.state().location.pgc_key())
    }

    /// Next audio stream the PGC offers (wrapping).
    pub fn cycle_audio(&mut self, mpv: &MpvPlayer) {
        let current = self.vm.state().registers.sprm(sprm::AUDIO) as u8;
        let Some(keys) = self
            .current_pgc()
            .map(|p| p.audio_map.keys().copied().collect::<Vec<_>>())
        else {
            return;
        };
        let next = keys
            .iter()
            .copied()
            .find(|&k| k > current)
            .or(keys.first().copied());
        if let Some(n) = next.filter(|&n| n != current) {
            self.feed(Event::SetAudio(n), mpv);
        }
    }

    /// Subtitles: off -> each stream the PGC offers -> off.
    pub fn cycle_subtitle(&mut self, mpv: &MpvPlayer) {
        let sp = self.vm.state().registers.sprm(sprm::SUBPICTURE) as u8;
        let (visible, current) = (sp & 0x40 != 0, sp & 0x3f);
        let Some(keys) = self
            .current_pgc()
            .map(|p| p.subpicture_map.keys().copied().collect::<Vec<_>>())
        else {
            return;
        };
        let raw = if !visible {
            keys.first().map(|&k| k | 0x40)
        } else {
            Some(
                keys.iter()
                    .find(|&&k| k > current)
                    .map_or(current, |&k| k | 0x40),
            )
        };
        if let Some(raw) = raw {
            self.feed(Event::SetSubpicture(raw), mpv);
        }
    }

    /// Next angle of the current title (wrapping).
    pub fn cycle_angle(&mut self, mpv: &MpvPlayer) {
        let regs = &self.vm.state().registers;
        let ttn = usize::from(regs.sprm(sprm::TTN));
        let angles = ttn
            .checked_sub(1)
            .and_then(|i| self.manifest.titles.get(i))
            .map_or(1, |t| t.angles);
        if angles > 1 {
            let next = (regs.sprm(sprm::ANGLE) as u8 % angles) + 1;
            self.feed(Event::SetAngle(next), mpv);
        }
    }

    /// Pause toggle while a cell plays (refused when the PGC prohibits it).
    pub fn toggle_pause(&mut self, mpv: &MpvPlayer) {
        if self.vm.state().playback == Playback::Cell
            && !self.clock.ended()
            && !self.prohibited(uop::PAUSE)
        {
            mpv.set_pause(!mpv.paused());
        }
    }

    /// Seeks `delta` seconds inside the current PGC.
    pub fn seek_by(&mut self, delta: f64, mpv: &MpvPlayer) -> Result<(), SeekRefusal> {
        self.seek_with(delta, mpv, |cells, cell, rel| {
            seek_guard::target_by(cells, cell, rel, delta)
        })
    }

    /// Seeks to `pgc_time` seconds from the PGC start (HUD slider).
    pub fn seek_to(&mut self, pgc_time: f64, mpv: &MpvPlayer) -> Result<(), SeekRefusal> {
        let delta = pgc_time - self.pgc_position().map_or(0.0, |(e, _)| e);
        self.seek_with(delta, mpv, |cells, _, _| {
            seek_guard::target_at(cells, pgc_time)
        })
    }

    fn seek_with(
        &mut self,
        delta: f64,
        mpv: &MpvPlayer,
        target: impl Fn(&[seek_guard::SeekCell], u8, f64) -> Option<seek_guard::SeekTarget>,
    ) -> Result<(), SeekRefusal> {
        let state = self.vm.state();
        let in_still = matches!(state.playback, Playback::Still { .. });
        let playing = state.playback == Playback::Cell && !self.clock.ended();
        seek_guard::check(state.buttons.is_some(), in_still, playing)?;
        let cell = state.location.cell;
        let pgc = self.current_pgc().ok_or(SeekRefusal::NotPlaying)?;
        let cells = seek_guard::seek_cells(
            &self.manifest,
            pgc,
            cell,
            state.location.pgn,
            self.seek_scope,
        );
        let rel = self.clock.relative().ok_or(SeekRefusal::NotPlaying)?;
        let t = target(&cells, cell, rel).ok_or(SeekRefusal::NotPlaying)?;
        plog!(
            "seek",
            "{delta:+.1} s -> cell {} at {:.3}",
            t.cell,
            t.offset
        );
        match self.clock.current().cloned() {
            Some(span) if t.cell == cell => {
                self.clock.on_seek();
                mpv.seek_exact(span.start + t.offset);
            }
            _ => self.feed(
                Event::TimeSearch {
                    cell: t.cell,
                    offset: (t.offset * 1000.0).round() as u32,
                },
                mpv,
            ),
        }
        Ok(())
    }

    /// `(elapsed, total)` seconds in the current seek scope (the PGC,
    /// or the current chapter when the scope is a program).
    pub fn pgc_position(&self) -> Option<(f64, f64)> {
        let loc = &self.vm.state().location;
        let cells = seek_guard::seek_cells(
            &self.manifest,
            self.current_pgc()?,
            loc.cell,
            loc.pgn,
            self.seek_scope,
        );
        seek_guard::position(&cells, loc.cell, self.clock.relative()?)
    }

    /// Script helper: ends an infinite still as a user skip would.
    pub fn skip_still(&mut self, mpv: &MpvPlayer) {
        if matches!(self.vm.state().playback, Playback::Still { .. }) {
            self.still_deadline = None;
            self.feed(Event::StillEnd, mpv);
        }
    }

    /// Number of buttons of the set on screen.
    pub fn button_count(&self) -> u8 {
        let sets = &self.manifest.button_sets;
        self.vm
            .state()
            .buttons
            .and_then(|i| sets.get(i))
            .map_or(0, |s| s.buttons.len().min(255) as u8)
    }

    pub fn status(&self) -> RuntimeStatus {
        let s = self.vm.state();
        let loc = s.location;
        RuntimeStatus {
            location: format!("{} pg {} cell {}", loc.pgc_key(), loc.pgn, loc.cell),
            cell_time: self.clock.relative(),
            still: match s.playback {
                Playback::Still { seconds } => Some(seconds),
                _ => None,
            },
            stopped: s.playback == Playback::Stopped,
            pgc_position: self.pgc_position(),
        }
    }
}
