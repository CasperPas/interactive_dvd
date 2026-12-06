//! Decoding of raw 8-byte commands into [`Command`].
//!
//! Bit positions follow the DVD-Video VM layout as implemented by
//! libdvdnav (used as a behavioural reference only): bits are numbered 63
//! (first byte, top bit) down to 0, and a field is named by its highest bit
//! and width. Decoding is total: any reserved type, sub-operation or
//! operator yields [`Command::Unknown`], never a panic.

use super::command_ast::*;
use super::command_decode_instructions::{jump, link, link_sub, set_system, set_v1, set_v2};

/// Reads `count` bits whose highest bit is `start` (63 = top bit of byte 0).
pub(super) fn bits(raw: u64, start: u32, count: u32) -> u64 {
    (raw >> (start + 1 - count)) & ((1u64 << count) - 1)
}

/// Same as [`bits`], narrowed: every field used here is at most 16 bits wide.
pub(super) fn field(raw: u64, start: u32, count: u32) -> u16 {
    bits(raw, start, count) as u16
}

pub(super) fn byte(raw: u64, start: u32) -> u8 {
    bits(raw, start, 8) as u8
}

/// Decodes one command. Never fails; reserved patterns become `Unknown`.
pub fn decode(bytes: [u8; 8]) -> Command {
    let raw = u64::from_be_bytes(bytes);
    decode_known(raw).unwrap_or(Command::Unknown {
        raw: RawBytes(bytes),
    })
}

fn decode_known(raw: u64) -> Option<Command> {
    Some(match bits(raw, 63, 3) {
        0 => Command::Special {
            cond: condition_v1(raw)?,
            special: special(raw)?,
        },
        1 if bits(raw, 60, 1) == 1 => Command::Jump {
            cond: condition_v2(raw)?,
            jump: jump(raw)?,
        },
        1 => Command::Link {
            cond: condition_v1(raw)?,
            link: link(raw)??,
        },
        2 => Command::SetSystem {
            cond: condition_v2(raw)?,
            set: set_system(raw)?,
            link: link(raw)?,
        },
        3 => Command::Set {
            cond: condition_v3(raw)?,
            set: set_v1(raw)?,
            link: link(raw)?,
        },
        4 => Command::SetCompareLink {
            set: set_v2(raw)?,
            cond: condition_v4(raw)?,
            link: link_sub(raw)?,
        },
        5 => Command::CompareSetLink {
            cond: condition_v4(raw)?,
            set: set_v2(raw)?,
            link: link_sub(raw)?,
        },
        6 => Command::CompareSetAlwaysLink {
            cond: condition_v4(raw)?,
            set: set_v2(raw)?,
            link: link_sub(raw)?,
        },
        _ => return None,
    })
}

/// An 8-bit register code: top bit set means SPRM (low 5 bits), otherwise
/// GPRM (low 4 bits).
pub(super) fn register(code: u8) -> Operand {
    if code & 0x80 != 0 {
        Operand::Sprm(code & 0x1f)
    } else {
        Operand::Gprm(code & 0x0f)
    }
}

/// Immediate 16-bit value whose top bit is `start`, or the register coded
/// in the low byte of that same 16-bit field.
pub(super) fn reg_or_data(raw: u64, immediate: bool, start: u32) -> Operand {
    if immediate {
        Operand::Imm(field(raw, start, 16))
    } else {
        register(byte(raw, start - 8))
    }
}

fn compare_op(raw: u64) -> Option<Option<CompareOp>> {
    Some(Some(match bits(raw, 54, 3) {
        0 => return Some(None),
        1 => CompareOp::And,
        2 => CompareOp::Eq,
        3 => CompareOp::Ne,
        4 => CompareOp::Ge,
        5 => CompareOp::Gt,
        6 => CompareOp::Le,
        _ => CompareOp::Lt,
    }))
}

fn make_condition(raw: u64, lhs: Operand, rhs: Operand) -> Option<Option<Condition>> {
    Some(compare_op(raw)?.map(|cmp| Condition { cmp, lhs, rhs }))
}

/// Byte 3 register against bytes 4..5 (immediate flag: bit 55).
fn condition_v1(raw: u64) -> Option<Option<Condition>> {
    let rhs = reg_or_data(raw, bits(raw, 55, 1) == 1, 31);
    make_condition(raw, register(byte(raw, 39)), rhs)
}

/// Byte 6 register against byte 7 register.
fn condition_v2(raw: u64) -> Option<Option<Condition>> {
    make_condition(raw, register(byte(raw, 15)), register(byte(raw, 7)))
}

/// Byte 2 register against bytes 6..7.
fn condition_v3(raw: u64) -> Option<Option<Condition>> {
    let rhs = reg_or_data(raw, bits(raw, 55, 1) == 1, 15);
    make_condition(raw, register(byte(raw, 47)), rhs)
}

/// GPRM in the low nibble of byte 1 against bytes 4..5.
fn condition_v4(raw: u64) -> Option<Option<Condition>> {
    let rhs = reg_or_data(raw, bits(raw, 55, 1) == 1, 31);
    make_condition(raw, Operand::Gprm(field(raw, 51, 4) as u8), rhs)
}

fn special(raw: u64) -> Option<Special> {
    Some(match bits(raw, 51, 4) {
        0 => Special::Nop,
        1 => Special::Goto { line: byte(raw, 7) },
        2 => Special::Break,
        3 => Special::SetTmpPml {
            level: field(raw, 11, 4) as u8,
            line: byte(raw, 7),
        },
        _ => return None,
    })
}
