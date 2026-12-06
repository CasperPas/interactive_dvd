//! Jumps between domains: first play, titles and chapters (with parental
//! blocks), and the system-space menus.

use super::command_ast::SystemSpace;
use super::interpreter::{Flow, Interpreter};
use super::registers::sprm;
use super::state::Domain;
use crate::manifest::{FIRST_PLAY_KEY, PgcEntry, menu_pgc_key, vts_menu_domain};

impl Interpreter {
    /// First play. A disc without a first-play PGC starts at VMGM PGC 1
    /// (libdvdnav falls back the same way).
    pub(super) fn jump_first_play(&mut self) -> Flow {
        let loc = &mut self.state.location;
        if self.manifest.pgcs.contains_key(FIRST_PLAY_KEY) {
            (loc.domain, loc.pgcn) = (Domain::FirstPlay, 0);
            return Flow::PlayPgc;
        }
        self.state.location.domain = Domain::VmgMenu;
        self.state.location.lu = self.menu_language_unit("vmgm");
        self.goto_pgc(1)
    }

    /// JumpTT: disc title `ttn`, chapter 1.
    pub(super) fn jump_title(&mut self, ttn: u8) -> Flow {
        let title = usize::from(ttn)
            .checked_sub(1)
            .and_then(|i| self.manifest.titles.get(i));
        match title.map(|t| (t.vts, t.vts_ttn)) {
            Some((vts, vts_ttn)) => self.jump_vts_ptt(vts, vts_ttn, 1),
            None => Flow::Stop,
        }
    }

    /// Chapter `pttn` of VTS title `vts_ttn`: PTT -> (PGC, program), then
    /// the program's first cell. Sets SPRM 4..7.
    pub(super) fn jump_vts_ptt(&mut self, vts: u8, vts_ttn: u8, pttn: u16) -> Flow {
        let Some(title) = self
            .manifest
            .titles
            .iter()
            .find(|t| t.vts == vts && t.vts_ttn == vts_ttn)
        else {
            return Flow::Stop;
        };
        let Some(part) = usize::from(pttn)
            .checked_sub(1)
            .and_then(|i| title.ptt.get(i))
        else {
            return Flow::Stop;
        };
        let Some(pgc) = self.manifest.pgcs.get(&part.pgc) else {
            return Flow::Stop;
        };
        let pgcn = self.parental_choice(vts, vts_ttn, pgc.number);
        let (ttn, pg) = (title.ttn, part.pg as u8);
        let loc = &mut self.state.location;
        (loc.domain, loc.vts, loc.pgcn) = (Domain::VtsTitle, vts, pgcn);
        let regs = &mut self.state.registers;
        regs.set_sprm(sprm::TTN, u16::from(ttn));
        regs.set_sprm(sprm::VTS_TTN, u16::from(vts_ttn));
        regs.set_sprm(sprm::TT_PGCN, pgcn);
        regs.set_sprm(sprm::PTTN, pttn);
        Flow::PlayPgcAt(pg)
    }

    /// Parental block, fixed level (SPRM 13, no UI): when the chosen PGC's
    /// parental mask excludes the level, the first PGC of the same VTS title
    /// whose mask admits it is used instead. Level 15 (off) admits all.
    fn parental_choice(&self, vts: u8, vts_ttn: u8, pgcn: u16) -> u16 {
        let level = usize::from(self.state.registers.sprm(sprm::PARENTAL_LEVEL));
        let level_mask = level
            .checked_sub(1)
            .and_then(|l| self.manifest.parental_masks.get(l))
            .and_then(|masks| masks.get(usize::from(vts)).copied());
        let Some(level_mask) = level_mask else {
            return pgcn;
        };
        let admits = |n: u16| {
            let key = crate::manifest::title_pgc_key(vts, n);
            self.manifest
                .pgcs
                .get(&key)
                .is_some_and(|p| p.parental_mask == 0 || p.parental_mask & level_mask != 0)
        };
        if admits(pgcn) {
            return pgcn;
        }
        (1u16..)
            .take_while(|&n| {
                self.manifest
                    .pgcs
                    .contains_key(&crate::manifest::title_pgc_key(vts, n))
            })
            .find(|&n| {
                let key = crate::manifest::title_pgc_key(vts, n);
                let same_title = self.manifest.pgcs[&key].entry == Some(PgcEntry::Title(vts_ttn));
                same_title && admits(n)
            })
            .unwrap_or(pgcn)
    }

    /// JumpSS / CallSS targets.
    pub(super) fn jump_system_space(&mut self, target: SystemSpace) -> Flow {
        match target {
            SystemSpace::FirstPlay => self.jump_first_play(),
            SystemSpace::VmgMenu { menu } => {
                self.enter_menu(Domain::VmgMenu, menu).unwrap_or(Flow::Stop)
            }
            SystemSpace::VtsMenu { vts, ttn, menu } => {
                if vts != 0 {
                    self.state.location.vts = vts;
                }
                // SPRM 5 takes the coded title number and SPRM 4 follows it,
                // as libdvdnav does; CallSS codes neither.
                if ttn != 0 {
                    let vts = self.state.location.vts;
                    let regs = &mut self.state.registers;
                    regs.set_sprm(sprm::VTS_TTN, u16::from(ttn));
                    if let Some(t) = self
                        .manifest
                        .titles
                        .iter()
                        .find(|t| t.vts == vts && t.vts_ttn == ttn)
                    {
                        regs.set_sprm(sprm::TTN, u16::from(t.ttn));
                    }
                }
                self.enter_menu(Domain::VtsMenu, menu).unwrap_or(Flow::Stop)
            }
            SystemSpace::VmgPgc { pgcn } => {
                self.state.location.domain = Domain::VmgMenu;
                self.state.location.lu = self.menu_language_unit("vmgm");
                self.goto_pgc(pgcn)
            }
        }
    }

    /// Enters the entry PGC of `menu` in a menu domain; `None` (state
    /// untouched) when the domain or menu does not exist.
    pub(super) fn enter_menu(&mut self, domain: Domain, menu: u8) -> Option<Flow> {
        let domain_id = match domain {
            Domain::VtsMenu if self.state.location.vts != 0 => {
                vts_menu_domain(self.state.location.vts)
            }
            Domain::VmgMenu => "vmgm".to_owned(),
            _ => return None,
        };
        let lu = self.menu_language_unit(&domain_id);
        let pgcn = (1u16..)
            .map_while(|n| Some((n, self.manifest.pgcs.get(&menu_pgc_key(&domain_id, lu, n))?)))
            .find(|(_, p)| p.entry == Some(PgcEntry::Menu(menu)))?
            .0;
        let loc = &mut self.state.location;
        (loc.domain, loc.lu, loc.pgcn) = (domain, lu, pgcn);
        Some(Flow::PlayPgc)
    }

    /// Language unit matching the menu language (SPRM 0), else the first.
    pub(super) fn menu_language_unit(&self, domain: &str) -> u8 {
        let wanted = self.state.registers.sprm(sprm::MENU_LANGUAGE).to_be_bytes();
        self.manifest
            .domains
            .get(domain)
            .and_then(|d| d.menu_languages.iter().position(|l| l.as_bytes() == wanted))
            .map_or(1, |i| i as u8 + 1)
    }
}
