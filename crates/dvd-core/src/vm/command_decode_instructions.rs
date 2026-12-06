//! Decoding of the instruction parts: links, jumps and calls, system sets
//! and arithmetic sets. Bit numbering as in [`super::command_decode`].

use super::command_ast::*;
use super::command_decode::{bits, byte, field, reg_or_data};

/// Link instruction selected by bits 51..48; `Some(None)` when that field
/// is 0 (no link, only meaningful for types 2 and 3).
pub(super) fn link(raw: u64) -> Option<Option<Link>> {
    let button = field(raw, 15, 6) as u8;
    Some(Some(match bits(raw, 51, 4) {
        0 => return Some(None),
        1 => Link::Sub(link_sub(raw)?),
        4 => Link::LinkPgcn {
            pgcn: field(raw, 14, 15),
        },
        5 => Link::LinkPttn {
            pttn: field(raw, 9, 10),
            button,
        },
        6 => Link::LinkPgn {
            pgn: field(raw, 6, 7) as u8,
            button,
        },
        7 => Link::LinkCn {
            cn: byte(raw, 7),
            button,
        },
        _ => return None,
    }))
}

/// Link sub-instruction: operation in bits 4..0, button in bits 15..10.
pub(super) fn link_sub(raw: u64) -> Option<LinkSub> {
    use LinkSubOp::*;
    let link = match bits(raw, 4, 5) {
        0 => NoLink,
        1 => TopCell,
        2 => NextCell,
        3 => PrevCell,
        5 => TopProgram,
        6 => NextProgram,
        7 => PrevProgram,
        9 => TopPgc,
        10 => NextPgc,
        11 => PrevPgc,
        12 => GoUpPgc,
        13 => TailPgc,
        16 => Resume,
        _ => return None,
    };
    Some(LinkSub {
        link,
        button: field(raw, 15, 6) as u8,
    })
}

pub(super) fn jump(raw: u64) -> Option<Jump> {
    let menu = field(raw, 19, 4) as u8;
    let space = || -> SystemSpace {
        match bits(raw, 23, 2) {
            0 => SystemSpace::FirstPlay,
            1 => SystemSpace::VmgMenu { menu },
            2 => SystemSpace::VtsMenu {
                vts: byte(raw, 31),
                ttn: byte(raw, 39),
                menu,
            },
            _ => SystemSpace::VmgPgc {
                pgcn: field(raw, 46, 15),
            },
        }
    };
    Some(match bits(raw, 51, 4) {
        1 => Jump::Exit,
        2 => Jump::JumpTt {
            ttn: field(raw, 22, 7) as u8,
        },
        3 => Jump::JumpVtsTt {
            ttn: field(raw, 22, 7) as u8,
        },
        5 => Jump::JumpVtsPtt {
            ttn: field(raw, 22, 7) as u8,
            pttn: field(raw, 41, 10),
        },
        6 => Jump::JumpSs { target: space() },
        8 => {
            // CallSS addresses the current title set only: vts/ttn are not coded.
            let target = match space() {
                SystemSpace::VtsMenu { menu, .. } => SystemSpace::VtsMenu {
                    vts: 0,
                    ttn: 0,
                    menu,
                },
                other => other,
            };
            Jump::CallSs {
                target,
                rsm_cell: byte(raw, 31),
            }
        }
        _ => return None,
    })
}

pub(super) fn set_system(raw: u64) -> Option<SetSystem> {
    let immediate = bits(raw, 60, 1) == 1;
    Some(match bits(raw, 59, 4) {
        1 => {
            // One byte per stream (bytes 3, 4, 5): bit 7 enables it, then
            // a 7-bit immediate or a GPRM number in the low nibble.
            let stream = |start: u32| {
                (bits(raw, start, 1) == 1).then(|| {
                    if immediate {
                        Operand::Imm(field(raw, start - 1, 7))
                    } else {
                        Operand::Gprm(field(raw, start - 4, 4) as u8)
                    }
                })
            };
            SetSystem::SetStn {
                audio: stream(39),
                subpicture: stream(31),
                angle: stream(23),
            }
        }
        // The spec codes the timer PGC as 16 bits in bytes 4..5; libdvdnav
        // reads byte 5 only. The full field is the documented layout.
        2 => SetSystem::SetNvTimer {
            seconds: reg_or_data(raw, immediate, 47),
            pgcn: field(raw, 31, 16),
        },
        3 => SetSystem::SetGprmMode {
            gprm: field(raw, 19, 4) as u8,
            counter: bits(raw, 23, 1) == 1,
            value: reg_or_data(raw, immediate, 47),
        },
        4 => SetSystem::SetAudioMix {
            value: reg_or_data(raw, immediate, 31),
        },
        6 => SetSystem::SetButton {
            value: reg_or_data(raw, immediate, 31),
        },
        _ => return None,
    })
}

fn set_op(raw: u64) -> Option<Option<SetOp>> {
    use SetOp::*;
    Some(Some(match bits(raw, 59, 4) {
        0 => return Some(None),
        1 => Mov,
        2 => Swap,
        3 => Add,
        4 => Sub,
        5 => Mul,
        6 => Div,
        7 => Mod,
        8 => Rnd,
        9 => And,
        10 => Or,
        11 => Xor,
        _ => return None,
    }))
}

/// Type 3 set: target GPRM in byte 3, source in bytes 4..5 (swap: byte 5).
pub(super) fn set_v1(raw: u64) -> Option<Option<SetOperation>> {
    let gprm = field(raw, 35, 4) as u8;
    Some(set_op(raw)?.map(|set| {
        let value = match set {
            SetOp::Swap => Operand::Gprm(field(raw, 19, 4) as u8),
            _ => reg_or_data(raw, bits(raw, 60, 1) == 1, 31),
        };
        SetOperation { set, gprm, value }
    }))
}

/// Types 4..6 set: target GPRM in byte 1, source in bytes 2..3 (swap: byte 3).
pub(super) fn set_v2(raw: u64) -> Option<Option<SetOperation>> {
    let gprm = field(raw, 51, 4) as u8;
    Some(set_op(raw)?.map(|set| {
        let value = match set {
            SetOp::Swap => Operand::Gprm(field(raw, 35, 4) as u8),
            _ => reg_or_data(raw, bits(raw, 60, 1) == 1, 47),
        };
        SetOperation { set, gprm, value }
    }))
}
