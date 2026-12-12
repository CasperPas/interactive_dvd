//! User operations: menu call and resume, chapter skip, angle and stream
//! changes, navigation timer. Each checks the current PGC's prohibited
//! user operations (UOP) mask first; a prohibited operation is ignored.
//!
//! libdvdnav does not enforce UOPs; this VM follows the spec here, so a
//! trace oracle must skip prohibited inputs the same way. One opt-in
//! exception: transport search (time search, chapter skip) can ignore
//! its UOP bits when the caller opts in via
//! `Interpreter::set_ignore_search_uops` — the player does, so discs
//! cannot lock the seek bar or chapter keys
//! (a copyright clip with every bit set is the usual case). Menu calls
//! and the other operations still follow the mask there.

use super::events::MenuKind;
use super::interpreter::{Flow, Interpreter};
use super::registers::sprm;
use super::state::{Domain, Playback};

/// UOP bit numbers (bit `n` of the PGC's prohibited-operation mask).
pub mod uop {
    pub const TIME_SEARCH: u32 = 5;
    pub const PREV_PROGRAM: u32 = 6;
    pub const NEXT_PROGRAM: u32 = 7;
    pub const FORWARD_SCAN: u32 = 8;
    pub const BACKWARD_SCAN: u32 = 9;
    pub const TITLE_MENU: u32 = 10;
    pub const ROOT_MENU: u32 = 11;
    pub const SUBPICTURE_MENU: u32 = 12;
    pub const AUDIO_MENU: u32 = 13;
    pub const ANGLE_MENU: u32 = 14;
    pub const CHAPTER_MENU: u32 = 15;
    pub const RESUME: u32 = 16;
    pub const BUTTON: u32 = 17;
    pub const PAUSE: u32 = 19;
    pub const AUDIO_CHANGE: u32 = 20;
    pub const SUBPICTURE_CHANGE: u32 = 21;
    pub const ANGLE_CHANGE: u32 = 22;
}

impl Interpreter {
    /// Menu key. From a title, resume information is saved first (current
    /// cell and offset). The title menu lives in the VMG, the others in the
    /// current title set. Nothing happens in first play or when the menu
    /// does not exist (libdvdnav behaviour).
    pub(super) fn menu_call(&mut self, menu: MenuKind) -> Flow {
        let bit = match menu {
            MenuKind::Title => uop::TITLE_MENU,
            MenuKind::Root => uop::ROOT_MENU,
            MenuKind::Subpicture => uop::SUBPICTURE_MENU,
            MenuKind::Audio => uop::AUDIO_MENU,
            MenuKind::Angle => uop::ANGLE_MENU,
            MenuKind::Chapter => uop::CHAPTER_MENU,
        };
        let domain = self.state.location.domain;
        if domain == Domain::FirstPlay || self.prohibited(bit) {
            return Flow::Wait;
        }
        if domain == Domain::VtsTitle {
            let (cell, offset) = (self.state.location.cell, self.state.cell_offset);
            self.save_resume(cell, offset);
        }
        let target = if menu == MenuKind::Title {
            Domain::VmgMenu
        } else {
            Domain::VtsMenu
        };
        self.enter_menu(target, menu.menu_id())
            .unwrap_or(Flow::Wait)
    }

    /// Resume key: from a menu, return to the title where the menu was
    /// called. Ignored in a title or without resume information.
    pub(super) fn resume_from_menu(&mut self) -> Flow {
        let in_title = self.state.location.domain == Domain::VtsTitle;
        if in_title || self.state.resume.is_none() || self.prohibited(uop::RESUME) {
            return Flow::Wait;
        }
        self.resume(0)
    }

    /// Next chapter: next program, or the PGC's tail after the last one.
    /// If that stops the VM, it falls back to the next cell; if that stops
    /// too, nothing happens (libdvdnav's next_pg_search).
    pub(super) fn next_chapter(&mut self) -> Flow {
        if self.search_prohibited(uop::NEXT_PROGRAM) {
            return Flow::Wait;
        }
        let count = self.pgc().map_or(0, |p| p.programs.len());
        let first_try = if usize::from(self.state.location.pgn) >= count {
            Flow::PgcPost
        } else {
            self.state.location.pgn += 1;
            Flow::PlayProgram
        };
        let saved = self.clone();
        self.run(first_try);
        if self.state.playback != Playback::Stopped {
            return Flow::Wait;
        }
        *self = saved.clone();
        self.run(Flow::CellPost);
        if self.state.playback == Playback::Stopped {
            *self = saved;
        }
        Flow::Wait
    }

    /// Previous chapter: previous program; from the first program, the last
    /// program of the `prev` PGC (its pre-commands run first, their output
    /// is discarded); otherwise nothing.
    pub(super) fn prev_chapter(&mut self) -> Flow {
        if self.search_prohibited(uop::PREV_PROGRAM) {
            return Flow::Wait;
        }
        if self.state.location.pgn > 1 {
            self.state.location.pgn -= 1;
            return Flow::PlayProgram;
        }
        let prev = self
            .pgc()
            .and_then(|p| p.prev.clone())
            .and_then(|k| self.manifest.pgcs.get(&k));
        let Some(prev) = prev.map(|p| p.number) else {
            return Flow::Wait;
        };
        // Discarded output must not count as sent: keep what the runtime saw.
        let (before, streams, buttons) = (self.out.len(), self.state.streams, self.state.buttons);
        self.run(Flow::GotoPgc(prev));
        self.out.truncate(before);
        (self.state.streams, self.state.buttons) = (streams, buttons);
        if self.state.playback == Playback::Stopped {
            return Flow::Wait;
        }
        self.state.location.pgn = self.pgc().map_or(1, |p| p.programs.len().max(1) as u8);
        Flow::PlayProgram
    }

    /// Angle key: SPRM 3 = `n` when the title has that angle; inside an
    /// angle block the matching cell plays from the current offset.
    pub(super) fn change_angle(&mut self, n: u8) -> Flow {
        if self.state.location.domain != Domain::VtsTitle || self.prohibited(uop::ANGLE_CHANGE) {
            return Flow::Wait;
        }
        let ttn = usize::from(self.state.registers.sprm(sprm::TTN));
        let angles = ttn
            .checked_sub(1)
            .and_then(|i| self.manifest.titles.get(i))
            .map_or(1, |t| t.angles);
        if n == 0 || n > angles {
            return Flow::Wait;
        }
        self.state.registers.set_sprm(sprm::ANGLE, u16::from(n));
        let Some(first) = self.angle_block_start() else {
            return Flow::Wait;
        };
        if self.state.playback != Playback::Cell {
            return Flow::Wait;
        }
        self.state.location.cell = first;
        Flow::PlayCell {
            offset: self.state.cell_offset,
        }
    }

    /// First cell of the angle block holding the current cell, if any.
    fn angle_block_start(&self) -> Option<u8> {
        use crate::manifest::{BlockMode, BlockType};
        let pgc = self.pgc()?;
        let mut cell = self.state.location.cell;
        loop {
            let c = pgc.cells.get(usize::from(cell).checked_sub(1)?)?;
            if c.block_type != BlockType::Angle || c.block_mode == BlockMode::Normal {
                return None;
            }
            if c.block_mode == BlockMode::First {
                return Some(cell);
            }
            cell -= 1;
        }
    }

    pub(super) fn change_audio(&mut self, n: u8) -> Flow {
        let available = self.pgc().is_some_and(|p| p.audio_map.contains_key(&n));
        if available && !self.prohibited(uop::AUDIO_CHANGE) {
            self.state.registers.set_sprm(sprm::AUDIO, u16::from(n));
            self.emit_streams();
        }
        Flow::Wait
    }

    pub(super) fn change_subpicture(&mut self, value: u8) -> Flow {
        let available = self
            .pgc()
            .is_some_and(|p| p.subpicture_map.contains_key(&(value & 0x3f)));
        if available && !self.prohibited(uop::SUBPICTURE_CHANGE) {
            self.state
                .registers
                .set_sprm(sprm::SUBPICTURE, u16::from(value & 0x7f));
            self.emit_streams();
        }
        Flow::Wait
    }

    /// Timer expiry: link to PGC SPRM 10 of the current domain and clear
    /// the timer. libdvdnav does not implement the navigation timer.
    pub(super) fn nav_timer_expired(&mut self) -> Flow {
        let pgcn = self.state.registers.sprm(sprm::NAV_TIMER_PGCN);
        if pgcn == 0 {
            return Flow::Wait;
        }
        self.state.registers.set_sprm(sprm::NAV_TIMER, 0);
        self.goto_pgc(pgcn)
    }
}
