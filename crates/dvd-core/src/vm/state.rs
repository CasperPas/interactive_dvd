//! Navigation state: where the VM is, what it waits for, what it can resume.

use serde::Serialize;

use super::registers::Registers;
use crate::manifest::{FIRST_PLAY_KEY, menu_pgc_key, title_pgc_key, vts_menu_domain};

/// The four DVD domains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    FirstPlay,
    VmgMenu,
    VtsMenu,
    VtsTitle,
}

impl Domain {
    /// Short name used in traces: `fp`, `vmgm`, `vtsm`, `vtst`.
    pub fn trace_name(self) -> &'static str {
        match self {
            Domain::FirstPlay => "fp",
            Domain::VmgMenu => "vmgm",
            Domain::VtsMenu => "vtsm",
            Domain::VtsTitle => "vtst",
        }
    }
}

/// Current position. Numbers are 1-based; 0 means "none yet".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Location {
    pub domain: Domain,
    /// Title set loaded for VTS domains (kept when moving to the VMG).
    pub vts: u8,
    /// Menu language unit of menu domains.
    pub lu: u8,
    pub pgcn: u16,
    pub pgn: u8,
    pub cell: u8,
}

impl Location {
    /// Manifest key of the current PGC.
    pub fn pgc_key(&self) -> String {
        self.pgc_key_for(self.pgcn)
    }

    /// Manifest key of PGC `pgcn` in the current domain and table.
    pub fn pgc_key_for(&self, pgcn: u16) -> String {
        match self.domain {
            Domain::FirstPlay => FIRST_PLAY_KEY.to_owned(),
            Domain::VmgMenu => menu_pgc_key("vmgm", self.lu, pgcn),
            Domain::VtsMenu => menu_pgc_key(&vts_menu_domain(self.vts), self.lu, pgcn),
            Domain::VtsTitle => title_pgc_key(self.vts, pgcn),
        }
    }
}

/// Resume information saved when leaving a title for a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ResumeInfo {
    pub vts: u8,
    pub pgcn: u16,
    /// Cell to resume at.
    pub cell: u8,
    /// Position inside that cell, in the runtime's unit (see [`super::Event`]).
    pub offset: u32,
    /// SPRM 4..8 at the time of the save.
    pub sprm: [u16; 5],
}

/// What the VM is waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Playback {
    /// Before `Start`.
    Idle,
    /// A cell is playing; waiting for `CellEnd`.
    Cell,
    /// Holding a still of `seconds` (255: infinite); waiting for `StillEnd`.
    Still {
        seconds: u8,
    },
    Stopped,
}

/// Program selection of a random or shuffle PGC.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RandomPrograms {
    /// Programs started so far in this PGC.
    pub played: u8,
    /// Shuffle: programs not played yet.
    pub remaining: Vec<u8>,
}

/// Small seedable generator (SplitMix64) for random/shuffle PGCs and the
/// random set operation; a fixed seed makes traces reproducible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform value in `0..n`; 0 when `n` is 0.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }
}

/// The complete VM state.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VmState {
    pub registers: Registers,
    pub location: Location,
    pub playback: Playback,
    pub resume: Option<ResumeInfo>,
    /// Index into `Manifest::button_sets` of the set on screen.
    pub buttons: Option<usize>,
    /// Position inside the playing cell, as last reported by the runtime.
    pub cell_offset: u32,
    pub random: RandomPrograms,
    pub rng: Rng,
    /// Last stream selection sent, to avoid repeating it.
    pub streams: Option<super::StreamSelection>,
}

impl VmState {
    pub fn new(seed: u64) -> Self {
        Self {
            registers: Registers::default(),
            location: Location {
                domain: Domain::FirstPlay,
                vts: 0,
                lu: 1,
                pgcn: 0,
                pgn: 0,
                cell: 0,
            },
            playback: Playback::Idle,
            resume: None,
            buttons: None,
            cell_offset: 0,
            random: RandomPrograms::default(),
            rng: Rng::new(seed),
            streams: None,
        }
    }
}
