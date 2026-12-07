//! General (GPRM) and system (SPRM) parameter registers.
//!
//! Write rules: navigation commands write GPRMs through set operations and
//! only SPRM 1, 2, 3 (SetSTN), 8 (SetHL_BTNN), 9, 10 (SetNVTMR), 11
//! (SetAMXMD) and 13 (SetTmpPML) through system sets; the interpreter
//! itself maintains SPRM 4..7 and 8 during playback. Nothing else writes
//! SPRMs, so the player-configuration registers keep their defaults.

use serde::Serialize;

use super::command_ast::Operand;

pub const GPRM_COUNT: usize = 16;
pub const SPRM_COUNT: usize = 24;
/// Highest button number SPRM 8 can hold (bits 15..10).
pub const MAX_BUTTON: u8 = 0x3f;

/// SPRM numbers used by the interpreter.
pub mod sprm {
    pub const MENU_LANGUAGE: usize = 0;
    pub const AUDIO: usize = 1;
    pub const SUBPICTURE: usize = 2;
    pub const ANGLE: usize = 3;
    pub const TTN: usize = 4;
    pub const VTS_TTN: usize = 5;
    pub const TT_PGCN: usize = 6;
    pub const PTTN: usize = 7;
    pub const HIGHLIGHT_BUTTON: usize = 8;
    pub const NAV_TIMER: usize = 9;
    pub const NAV_TIMER_PGCN: usize = 10;
    pub const AUDIO_MIX: usize = 11;
    pub const PARENTAL_LEVEL: usize = 13;
}

/// The register file. GPRMs in counter mode count up one per second of
/// playback time reported through [`Registers::advance_time`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Registers {
    gprm: [u16; GPRM_COUNT],
    counter_mode: [bool; GPRM_COUNT],
    /// Clock value (seconds) when each counter-mode GPRM was last written.
    counter_start: [u64; GPRM_COUNT],
    clock: u64,
    sprm: [u16; SPRM_COUNT],
}

impl Default for Registers {
    /// GPRMs 0; SPRMs at the player defaults libdvdnav uses: English menus
    /// and initial languages, audio 15 and subpicture 62 (none chosen yet),
    /// angle/title/chapter 1, button 1, parental level 15 (off), country
    /// "US", region-free, pan-scan preference, all audio types supported.
    fn default() -> Self {
        let mut sprm = [0u16; SPRM_COUNT];
        let en = u16::from_be_bytes(*b"en");
        sprm[sprm::MENU_LANGUAGE] = en;
        sprm[sprm::AUDIO] = 15;
        sprm[sprm::SUBPICTURE] = 62;
        sprm[sprm::ANGLE] = 1;
        sprm[sprm::TTN] = 1;
        sprm[sprm::VTS_TTN] = 1;
        sprm[sprm::PTTN] = 1;
        sprm[sprm::HIGHLIGHT_BUTTON] = 1 << 10;
        sprm[12] = u16::from_be_bytes(*b"US");
        sprm[sprm::PARENTAL_LEVEL] = 15;
        sprm[14] = 0x0100;
        sprm[15] = 0x7cfc;
        sprm[16] = en;
        sprm[18] = en;
        sprm[20] = 0x0001;
        Self {
            gprm: [0; GPRM_COUNT],
            counter_mode: [false; GPRM_COUNT],
            counter_start: [0; GPRM_COUNT],
            clock: 0,
            sprm,
        }
    }
}

impl Registers {
    /// Current value of GPRM `n` (out-of-range numbers read 0).
    pub fn gprm(&self, n: usize) -> u16 {
        let Some(&value) = self.gprm.get(n) else {
            return 0;
        };
        if self.counter_mode[n] {
            let elapsed = self.clock.saturating_sub(self.counter_start[n]);
            value.wrapping_add(elapsed as u16)
        } else {
            value
        }
    }

    /// Current value of SPRM `n` (out-of-range numbers read 0).
    pub fn sprm(&self, n: usize) -> u16 {
        self.sprm.get(n).copied().unwrap_or(0)
    }

    /// True when GPRM `n` is in counter mode.
    pub fn is_counter(&self, n: usize) -> bool {
        self.counter_mode.get(n).copied().unwrap_or(false)
    }

    /// True while the registers can change by time alone: a GPRM is in
    /// counter mode, or the navigation timer (SPRM 9) is set. What the VM
    /// does at a later moment cannot be predicted from the state then.
    pub fn is_time_dependent(&self) -> bool {
        self.counter_mode.contains(&true) || self.sprm(sprm::NAV_TIMER) != 0
    }

    /// All sixteen GPRM values as currently read.
    pub fn gprms(&self) -> [u16; GPRM_COUNT] {
        std::array::from_fn(|n| self.gprm(n))
    }

    /// Reads an operand.
    pub fn read(&self, op: Operand) -> u16 {
        match op {
            Operand::Gprm(n) => self.gprm(usize::from(n)),
            Operand::Sprm(n) => self.sprm(usize::from(n)),
            Operand::Imm(v) => v,
        }
    }

    /// Writes GPRM `n`; a counter restarts counting from `value`.
    pub fn set_gprm(&mut self, n: usize, value: u16) {
        if n < GPRM_COUNT {
            self.gprm[n] = value;
            self.counter_start[n] = self.clock;
        }
    }

    /// Switches GPRM `n` between register and counter mode, then writes it.
    pub fn set_gprm_mode(&mut self, n: usize, counter: bool, value: u16) {
        if n < GPRM_COUNT {
            self.counter_mode[n] = counter;
            self.set_gprm(n, value);
        }
    }

    /// Writes SPRM `n`; only the interpreter calls this (see module docs).
    pub(crate) fn set_sprm(&mut self, n: usize, value: u16) {
        if n < SPRM_COUNT {
            self.sprm[n] = value;
        }
    }

    /// Advances the playback clock that drives counter-mode GPRMs.
    pub fn advance_time(&mut self, seconds: u32) {
        self.clock = self.clock.saturating_add(u64::from(seconds));
    }

    /// Highlighted button number (SPRM 8 / 1024).
    pub fn button(&self) -> u8 {
        (self.sprm(sprm::HIGHLIGHT_BUTTON) >> 10) as u8
    }

    pub(crate) fn set_button(&mut self, button: u8) {
        self.set_sprm(sprm::HIGHLIGHT_BUTTON, u16::from(button) << 10);
    }
}
