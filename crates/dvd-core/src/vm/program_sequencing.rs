//! Order of cells and programs inside a PGC: program and chapter numbers
//! of the current cell, the cell after a finished one (angle blocks), and
//! random/shuffle program draws.

use super::interpreter::{Flow, Interpreter};
use super::registers::sprm;
use super::state::{Domain, Playback};
use super::user_operations::uop;
use crate::manifest::{BlockMode, BlockType, PlaybackMode};

impl Interpreter {
    /// Time search inside the current PGC: plays cell `cell` from `offset`.
    pub(super) fn time_search(&mut self, cell: u8, offset: u32) -> Flow {
        let in_range = self
            .pgc()
            .is_some_and(|p| cell >= 1 && usize::from(cell) <= p.cells.len());
        let blocked = self.state.playback != Playback::Cell
            || self.state.buttons.is_some()
            || self.search_prohibited(uop::TIME_SEARCH);
        if !in_range || blocked {
            return Flow::Wait;
        }
        self.state.location.cell = cell;
        Flow::PlayCell { offset }
    }

    /// Sequential PGCs start at program 1; random/shuffle ones draw one.
    pub(super) fn first_program(&mut self, mode: PlaybackMode) -> Flow {
        match mode {
            PlaybackMode::Sequential => Flow::PlayProgram,
            _ => self.next_random_program(mode),
        }
    }

    /// Draws the next program of a random (repeats allowed) or shuffle (no
    /// repeats) PGC; after `n` programs the PGC ends.
    pub(super) fn next_random_program(&mut self, mode: PlaybackMode) -> Flow {
        let (n, shuffle) = match mode {
            PlaybackMode::Random(n) => (n, false),
            PlaybackMode::Shuffle(n) => (n, true),
            PlaybackMode::Sequential => return Flow::PgcPost,
        };
        let count = self.pgc().map_or(0, |p| p.programs.len()) as u64;
        let r = &mut self.state.random;
        if r.played >= n || count == 0 || (shuffle && r.remaining.is_empty()) {
            return Flow::PgcPost;
        }
        let pg = if shuffle {
            let i = self.state.rng.below(r.remaining.len() as u64) as usize;
            r.remaining.remove(i)
        } else {
            1 + self.state.rng.below(count) as u8
        };
        r.played += 1;
        self.state.location.pgn = pg;
        Flow::PlayProgram
    }

    /// Sets the program number from the current cell and, in titles, the
    /// chapter register. False when the cell is past the PGC's last cell.
    pub(super) fn update_program_number(&mut self) -> bool {
        let Some(pgc) = self.pgc() else { return false };
        let cell = self.state.location.cell;
        if usize::from(cell) > pgc.cells.len() || cell == 0 {
            return false;
        }
        let pgn = pgc
            .programs
            .iter()
            .take_while(|&&first| first <= cell)
            .count()
            .max(1) as u8;
        self.state.location.pgn = pgn;
        if self.state.location.domain == Domain::VtsTitle
            && let Some(part) = self.current_part()
        {
            self.state.registers.set_sprm(sprm::PTTN, part);
        }
        true
    }

    /// Chapter of the current (PGC, program): the exact PTT entry, else the
    /// last one of this PGC starting before the program (as libdvdnav).
    fn current_part(&self) -> Option<u16> {
        let (loc, regs) = (&self.state.location, &self.state.registers);
        let vts_ttn = regs.sprm(sprm::VTS_TTN) as u8;
        let title = self
            .manifest
            .titles
            .iter()
            .find(|t| t.vts == loc.vts && t.vts_ttn == vts_ttn)?;
        let key = loc.pgc_key();
        let pg = u16::from(loc.pgn);
        let in_pgc = || (1u16..).zip(&title.ptt).filter(|(_, p)| p.pgc == key);
        in_pgc()
            .find(|(_, p)| p.pg == pg)
            .or_else(|| in_pgc().filter(|(_, p)| p.pg < pg).last())
            .map(|(n, _)| n)
    }

    /// Moves past the finished cell: skips the other angles of an angle
    /// block; random/shuffle PGCs draw a new program at a program end.
    pub(super) fn next_cell(&mut self) -> Flow {
        let manifest = self.shared_manifest();
        let Some(pgc) = self.pgc_in(&manifest) else {
            return Flow::Stop;
        };
        let cell = self.state.location.cell;
        let Some(c) = cell
            .checked_sub(1)
            .and_then(|i| pgc.cells.get(usize::from(i)))
        else {
            return Flow::PgcPost;
        };
        let mut next = cell.saturating_add(1);
        if c.block_type == BlockType::Angle && c.block_mode != BlockMode::Normal {
            while pgc
                .cells
                .get(usize::from(next) - 1)
                .is_some_and(|n| matches!(n.block_mode, BlockMode::InBlock | BlockMode::Last))
            {
                next = next.saturating_add(1);
            }
        }
        if pgc.playback_mode != PlaybackMode::Sequential {
            let next_program_start = pgc
                .programs
                .get(usize::from(self.state.location.pgn))
                .copied();
            if next_program_start.is_none_or(|start| next >= start) {
                return self.next_random_program(pgc.playback_mode);
            }
        }
        self.state.location.cell = next;
        Flow::PlayCell { offset: 0 }
    }
}
