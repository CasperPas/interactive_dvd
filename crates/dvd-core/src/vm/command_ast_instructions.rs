//! Instruction parts of [`Command`](super::Command): links, jumps and
//! calls, system sets and arithmetic sets.

use serde::Serialize;

use super::command_ast::Operand;

/// Link instructions (type 1 link form, and the optional link of types 2 and 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Link {
    /// LinkSIns: a sub-instruction, see [`LinkSub`].
    Sub(LinkSub),
    LinkPgcn {
        pgcn: u16,
    },
    /// Link to part of title `pttn` of the current title; `button` 0 keeps SPRM 8.
    LinkPttn {
        pttn: u16,
        button: u8,
    },
    LinkPgn {
        pgn: u8,
        button: u8,
    },
    LinkCn {
        cn: u8,
        button: u8,
    },
}

/// A link sub-instruction with its optional highlight button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LinkSub {
    pub link: LinkSubOp,
    /// Button to highlight (SPRM 8 = button x 1024); 0 keeps the current one.
    pub button: u8,
}

/// The link sub-instruction codes (5 bits; gaps are reserved).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkSubOp {
    NoLink,
    TopCell,
    NextCell,
    PrevCell,
    TopProgram,
    NextProgram,
    PrevProgram,
    TopPgc,
    NextPgc,
    PrevPgc,
    GoUpPgc,
    TailPgc,
    Resume,
}

/// Jump and call instructions (type 1 jump form).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Jump {
    Exit,
    JumpTt {
        ttn: u8,
    },
    JumpVtsTt {
        ttn: u8,
    },
    JumpVtsPtt {
        ttn: u8,
        pttn: u16,
    },
    JumpSs {
        target: SystemSpace,
    },
    /// Call into system space, saving resume information; `rsm_cell` 0
    /// resumes at the current cell.
    CallSs {
        target: SystemSpace,
        rsm_cell: u8,
    },
}

/// Targets of JumpSS / CallSS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "space", rename_all = "snake_case")]
pub enum SystemSpace {
    FirstPlay,
    VmgMenu {
        menu: u8,
    },
    /// `vts` and `ttn` are 0 in CallSS (current title set).
    VtsMenu {
        vts: u8,
        ttn: u8,
        menu: u8,
    },
    VmgPgc {
        pgcn: u16,
    },
}

/// SetSystem instructions (type 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SetSystem {
    /// SetSTN: optional new audio, subpicture and angle numbers (SPRM 1, 2, 3).
    SetStn {
        audio: Option<Operand>,
        subpicture: Option<Operand>,
        angle: Option<Operand>,
    },
    /// SetNVTMR: navigation timer seconds (SPRM 9) and target PGC (SPRM 10).
    SetNvTimer { seconds: Operand, pgcn: u16 },
    /// SetGPRMMD: set a general register and its counter/register mode.
    SetGprmMode {
        gprm: u8,
        counter: bool,
        value: Operand,
    },
    /// SetAMXMD: audio mixing mode (SPRM 11).
    SetAudioMix { value: Operand },
    /// SetHL_BTNN: highlighted button (SPRM 8, button x 1024).
    SetButton { value: Operand },
}

/// An arithmetic set on a general register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SetOperation {
    pub set: SetOp,
    /// Target general register.
    pub gprm: u8,
    /// Source; for [`SetOp::Swap`] always a general register.
    pub value: Operand,
}

/// Set operators (4 bits; 12..15 are reserved).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetOp {
    Mov,
    Swap,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    /// Random number in `1..=value`.
    Rnd,
    And,
    Or,
    Xor,
}
