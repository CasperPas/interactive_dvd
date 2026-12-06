//! Processing of links and jumps that end a command list, and resume (RSM).

use super::command_ast::{Jump, Link, LinkSub, LinkSubOp};
use super::command_exec::Transfer;
use super::interpreter::{Flow, Interpreter};
use super::registers::sprm;
use super::state::{Domain, ResumeInfo};

impl Interpreter {
    /// Turns a transfer into the next flow. `fallthrough` is where control
    /// goes when nothing jumps (LinkNoLink, or a link that cannot apply).
    pub(super) fn transfer(&mut self, t: Transfer, fallthrough: Flow) -> Flow {
        match t {
            Transfer::Link(link) => self.link(link, fallthrough),
            Transfer::Jump(jump) => self.jump(jump),
        }
    }

    fn highlight(&mut self, button: u8) {
        if button != 0 {
            self.state.registers.set_button(button);
        }
    }

    fn link(&mut self, link: Link, fallthrough: Flow) -> Flow {
        let loc = self.state.location;
        match link {
            Link::Sub(sub) => self.link_sub(sub, fallthrough),
            Link::LinkPgcn { pgcn } => self.goto_pgc(pgcn),
            Link::LinkPttn { pttn, button } => {
                self.highlight(button);
                // Only meaningful in a title; libdvdnav asserts elsewhere,
                // here the link is ignored.
                if loc.domain != Domain::VtsTitle {
                    return fallthrough;
                }
                let ttn = self.state.registers.sprm(sprm::VTS_TTN) as u8;
                self.jump_vts_ptt(loc.vts, ttn, pttn)
            }
            Link::LinkPgn { pgn, button } => {
                self.highlight(button);
                self.state.location.pgn = pgn;
                Flow::PlayProgram
            }
            Link::LinkCn { cn, button } => {
                self.highlight(button);
                self.state.location.cell = cn;
                Flow::PlayCell { offset: 0 }
            }
        }
    }

    fn link_sub(&mut self, sub: LinkSub, fallthrough: Flow) -> Flow {
        if sub.link == LinkSubOp::Resume {
            return self.resume(sub.button);
        }
        self.highlight(sub.button);
        let loc = &mut self.state.location;
        match sub.link {
            LinkSubOp::NoLink => fallthrough,
            LinkSubOp::TopCell => Flow::PlayCell { offset: 0 },
            LinkSubOp::NextCell => {
                loc.cell = loc.cell.saturating_add(1);
                Flow::PlayCell { offset: 0 }
            }
            LinkSubOp::PrevCell => {
                loc.cell = loc.cell.saturating_sub(1).max(1);
                Flow::PlayCell { offset: 0 }
            }
            LinkSubOp::TopProgram => Flow::PlayProgram,
            LinkSubOp::NextProgram => {
                loc.pgn = loc.pgn.saturating_add(1);
                Flow::PlayProgram
            }
            LinkSubOp::PrevProgram => {
                loc.pgn = loc.pgn.saturating_sub(1).max(1);
                Flow::PlayProgram
            }
            LinkSubOp::TopPgc => Flow::PlayPgc,
            LinkSubOp::NextPgc => self.linked_pgc(|p| p.next.clone()),
            LinkSubOp::PrevPgc => self.linked_pgc(|p| p.prev.clone()),
            LinkSubOp::GoUpPgc => self.linked_pgc(|p| p.goup.clone()),
            LinkSubOp::TailPgc => Flow::PgcPost,
            LinkSubOp::Resume => Flow::Wait,
        }
    }

    /// Follows the next/prev/goup link of the current PGC; a missing link
    /// stops (libdvdnav treats it as a fatal disc error).
    fn linked_pgc(&mut self, pick: impl Fn(&crate::manifest::Pgc) -> Option<String>) -> Flow {
        let target = self
            .pgc()
            .and_then(pick)
            .and_then(|k| self.manifest.pgcs.get(&k));
        match target {
            Some(p) => Flow::GotoPgc(p.number),
            None => Flow::Stop,
        }
    }

    /// PGC `pgcn` of the current domain, if it exists. In first play,
    /// PGC numbers address the VMG menu table (libdvdnav uses the VMGM
    /// table there too), so the domain becomes VMGM.
    pub(super) fn goto_pgc(&mut self, pgcn: u16) -> Flow {
        if self.state.location.domain == Domain::FirstPlay {
            self.state.location.domain = Domain::VmgMenu;
            self.state.location.lu = self.menu_language_unit("vmgm");
        }
        let key = self.state.location.pgc_key_for(pgcn);
        if self.manifest.pgcs.contains_key(&key) {
            Flow::GotoPgc(pgcn)
        } else {
            Flow::Stop
        }
    }

    fn jump(&mut self, jump: Jump) -> Flow {
        match jump {
            Jump::Exit => Flow::Stop,
            Jump::JumpTt { ttn } => self.jump_title(ttn),
            Jump::JumpVtsTt { ttn } => self.jump_vts_ptt(self.state.location.vts, ttn, 1),
            Jump::JumpVtsPtt { ttn, pttn } => self.jump_vts_ptt(self.state.location.vts, ttn, pttn),
            Jump::JumpSs { target } => self.jump_system_space(target),
            Jump::CallSs { target, rsm_cell } => {
                // The resume point is the given cell from its start, or the
                // current cell from its start (CallSS carries no position).
                if self.state.location.domain == Domain::VtsTitle {
                    let cell = if rsm_cell != 0 {
                        rsm_cell
                    } else {
                        self.state.location.cell
                    };
                    self.save_resume(cell, 0);
                }
                self.jump_system_space(target)
            }
        }
    }

    /// Saves resume information (cell, offset and SPRM 4..8).
    pub(super) fn save_resume(&mut self, cell: u8, offset: u32) {
        let regs = &self.state.registers;
        let loc = self.state.location;
        self.state.resume = Some(ResumeInfo {
            vts: loc.vts,
            pgcn: loc.pgcn,
            cell,
            offset,
            sprm: std::array::from_fn(|i| regs.sprm(sprm::TTN + i)),
        });
    }

    /// RSM: back to the saved title cell and offset with SPRM 4..8 restored;
    /// `button` (if not 0) is highlighted afterwards. Pre-commands do not
    /// run. Without resume information the VM stops (libdvdnav: Exit).
    pub(super) fn resume(&mut self, button: u8) -> Flow {
        let Some(r) = self.state.resume else {
            return Flow::Stop;
        };
        let loc = &mut self.state.location;
        (loc.domain, loc.vts, loc.pgcn) = (Domain::VtsTitle, r.vts, r.pgcn);
        for (i, value) in r.sprm.iter().enumerate() {
            self.state.registers.set_sprm(sprm::TTN + i, *value);
        }
        self.highlight(button);
        if r.cell == 0 {
            self.state.location.pgn = 1;
            return Flow::PlayProgram;
        }
        self.state.location.cell = r.cell;
        if !self.update_program_number() {
            return Flow::PgcPost;
        }
        Flow::PlayCellExact { offset: r.offset }
    }
}
