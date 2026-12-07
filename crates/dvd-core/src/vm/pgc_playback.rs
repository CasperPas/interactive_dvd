//! PGC playback: pre-commands, programs, cells (angle blocks), stills, cell
//! commands, post-commands, sequential/random/shuffle order.

use super::command_exec::run_commands;
use super::events::{Action, StillTime};
use super::interpreter::{Flow, Interpreter};
use super::registers::sprm;
use super::state::{Domain, Playback, RandomPrograms};
use super::vm_command::VmCommand;
use crate::manifest::{BlockMode, BlockType, PlaybackMode};

impl Interpreter {
    /// Runs a command list; a transfer is processed, otherwise `next`. When
    /// the event's command budget runs out the VM stops, as it does when
    /// the flow budget runs out.
    pub(super) fn run_list(&mut self, commands: &[VmCommand], next: Flow) -> Flow {
        let s = &mut self.state;
        match run_commands(commands, &mut s.registers, &mut s.rng, &mut self.budget) {
            Ok(Some(t)) => self.transfer(t, next),
            Ok(None) => next,
            Err(_) => Flow::Stop,
        }
    }

    pub(super) fn play_pgc(&mut self, start_pg: Option<u8>) -> Flow {
        let manifest = self.shared_manifest();
        let Some(pgc) = self.pgc_in(&manifest) else {
            return Flow::Stop;
        };
        let loc = &mut self.state.location;
        (loc.pgn, loc.cell) = (1, 0);
        if loc.domain == Domain::VtsTitle {
            let pgcn = loc.pgcn;
            self.state.registers.set_sprm(sprm::TT_PGCN, pgcn);
        }
        self.state.random = RandomPrograms {
            played: 0,
            remaining: (1..=pgc.programs.len() as u8).collect(),
        };
        // Random/shuffle PGCs always draw their first program: chapters
        // have no fixed position in them.
        let next = match start_pg {
            Some(pg) if pgc.playback_mode == PlaybackMode::Sequential => {
                self.state.location.pgn = pg;
                Flow::PlayProgram
            }
            _ => self.first_program(pgc.playback_mode),
        };
        self.run_list(&pgc.pre, next)
    }

    pub(super) fn play_program(&mut self) -> Flow {
        let pgn = self.state.location.pgn;
        let first = self
            .pgc()
            .and_then(|p| p.programs.get(usize::from(pgn).checked_sub(1)?).copied());
        match first {
            Some(cell) => {
                self.state.location.cell = cell;
                Flow::PlayCell { offset: 0 }
            }
            None => Flow::PgcPost,
        }
    }

    pub(super) fn play_cell(&mut self, offset: u32, enter_angle_block: bool) -> Flow {
        let manifest = self.shared_manifest();
        let Some(pgc) = self.pgc_in(&manifest) else {
            return Flow::Stop;
        };
        let mut cell = self.state.location.cell;
        let Some(c) = cell
            .checked_sub(1)
            .and_then(|i| pgc.cells.get(usize::from(i)))
        else {
            return Flow::PgcPost;
        };
        if enter_angle_block && c.block_mode == BlockMode::First && c.block_type == BlockType::Angle
        {
            // Angle n of a block is its n-th cell (angle 0 counts as 1). An
            // angle past the block's end keeps the first cell, as libdvdnav
            // does after its invalid-angle-block check. SetSTN can store any
            // 16-bit value in SPRM 3, so the sum is formed in u32 and a cell
            // number above 255 is simply past the end.
            let angle = u32::from(self.state.registers.sprm(sprm::ANGLE).max(1));
            let target = u8::try_from(u32::from(cell) + angle - 1).ok();
            let fits = target
                .and_then(|t| pgc.cells.get(usize::from(t) - 1))
                .is_some_and(|t| {
                    t.block_type == BlockType::Angle && t.block_mode != BlockMode::Normal
                });
            if let (true, Some(target)) = (fits, target) {
                cell = target;
            }
        }
        self.state.location.cell = cell;
        if !self.update_program_number() {
            return Flow::PgcPost;
        }
        let cell_ref = pgc.cells[usize::from(cell) - 1].cell_ref.clone();
        self.emit_streams();
        self.state.playback = Playback::Cell;
        self.state.cell_offset = offset;
        self.emit(Action::PlayCell {
            cell_ref,
            start_offset: offset,
        });
        self.enter_button_set()
    }

    pub(super) fn cell_end(&mut self) -> Flow {
        if self.state.playback != Playback::Cell {
            return Flow::Wait;
        }
        let Some(pgc) = self.pgc() else {
            return Flow::Stop;
        };
        let cell = usize::from(self.state.location.cell);
        let mut still = pgc
            .cells
            .get(cell.wrapping_sub(1))
            .map_or(0, |c| c.still_time);
        // At the end of the last cell a PGC still applies when the cell has
        // none of its own (libdvdnav's position logic).
        if still == 0 && cell >= pgc.cells.len() {
            still = pgc.still_time;
        }
        if still == 0 {
            return Flow::CellPost;
        }
        self.state.playback = Playback::Still { seconds: still };
        let time = if still == 255 {
            StillTime::Infinite
        } else {
            StillTime::Seconds(still)
        };
        self.emit(Action::Still(time));
        Flow::Wait
    }

    pub(super) fn still_end(&mut self) -> Flow {
        match self.state.playback {
            Playback::Still { .. } => Flow::CellPost,
            _ => Flow::Wait,
        }
    }

    /// The cell command (a one-command list), then [`Flow::NextCell`].
    pub(super) fn cell_post(&mut self) -> Flow {
        let manifest = self.shared_manifest();
        let Some(pgc) = self.pgc_in(&manifest) else {
            return Flow::Stop;
        };
        let cell = usize::from(self.state.location.cell);
        let cmd = cell
            .checked_sub(1)
            .and_then(|i| pgc.cells.get(i))
            .and_then(|c| usize::from(c.cmd).checked_sub(1))
            .and_then(|i| pgc.cell_cmds.get(i));
        match cmd {
            Some(cmd) => self.run_list(std::slice::from_ref(cmd), Flow::NextCell),
            None => Flow::NextCell,
        }
    }

    pub(super) fn pgc_post(&mut self) -> Flow {
        let manifest = self.shared_manifest();
        let Some(pgc) = self.pgc_in(&manifest) else {
            return Flow::Stop;
        };
        // Without a next PGC the VM stops (libdvdnav: Exit).
        let next = match pgc.next.as_deref().and_then(|k| self.manifest.pgcs.get(k)) {
            Some(n) => Flow::GotoPgc(n.number),
            None => Flow::Stop,
        };
        self.run_list(&pgc.post, next)
    }
}
