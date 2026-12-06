//! Structured form of the 8-byte DVD navigation commands.
//!
//! The seven command types of the DVD-Video VM are kept apart because each
//! one ties its condition, set and link together differently (see
//! [`Command`]). Everything serialises to tagged JSON objects so a manifest
//! reader can see the decoded form; the raw bytes always travel alongside in
//! [`VmCommand`](super::VmCommand).

use serde::Serialize;

pub use super::command_ast_instructions::*;

/// One decoded navigation command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Command {
    /// Type 0: `if cond { special }`.
    Special {
        cond: Option<Condition>,
        special: Special,
    },
    /// Type 1 (link form): `if cond { link }`.
    Link { cond: Option<Condition>, link: Link },
    /// Type 1 (jump form): `if cond { jump }`.
    Jump { cond: Option<Condition>, jump: Jump },
    /// Type 2: `if cond { system set; link }`.
    SetSystem {
        cond: Option<Condition>,
        set: SetSystem,
        link: Option<Link>,
    },
    /// Type 3: `if cond { set; link }`.
    Set {
        cond: Option<Condition>,
        set: Option<SetOperation>,
        link: Option<Link>,
    },
    /// Type 4: `set; if cond { link }`.
    SetCompareLink {
        set: Option<SetOperation>,
        cond: Option<Condition>,
        link: LinkSub,
    },
    /// Type 5: `if cond { set; link }`.
    CompareSetLink {
        cond: Option<Condition>,
        set: Option<SetOperation>,
        link: LinkSub,
    },
    /// Type 6: `if cond { set }; link` (the link runs whatever the condition).
    CompareSetAlwaysLink {
        cond: Option<Condition>,
        set: Option<SetOperation>,
        link: LinkSub,
    },
    /// A bit pattern with a reserved type, sub-operation or operator.
    Unknown { raw: RawBytes },
}

/// The eight raw bytes, serialised as 16 lowercase hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawBytes(pub [u8; 8]);

impl std::fmt::Display for RawBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl Serialize for RawBytes {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

/// A register or an immediate value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operand {
    /// General parameter register 0..15.
    Gprm(u8),
    /// System parameter register 0..23 (decoded values up to 31 read as 0).
    Sprm(u8),
    Imm(u16),
}

/// Comparison operators of conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareOp {
    /// Bitwise test: `lhs & rhs != 0`.
    And,
    Eq,
    Ne,
    Ge,
    Gt,
    Le,
    Lt,
}

/// A structured condition: `lhs cmp rhs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Condition {
    pub cmp: CompareOp,
    pub lhs: Operand,
    pub rhs: Operand,
}

/// Type 0 special instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Special {
    Nop,
    /// Continue at 1-based command line `line` of the same list.
    Goto {
        line: u8,
    },
    /// Stop evaluating the command list without a link.
    Break,
    /// Set the parental level (SPRM 13) and continue at `line`.
    SetTmpPml {
        level: u8,
        line: u8,
    },
}
