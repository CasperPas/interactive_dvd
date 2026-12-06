//! Decode table, control flow: (raw bytes, expected command) for the
//! special instructions, links, jumps and calls, plus every link
//! sub-instruction code and the reserved patterns.

mod decode_helpers;

use CompareOp::*;
use Operand::{Gprm, Imm, Sprm};
use decode_helpers::*;
use dvd_core::vm::*;

fn table() -> Vec<(&'static str, Command)> {
    let special = |c, s| Command::Special {
        cond: c,
        special: s,
    };
    let vts_menu = |vts, ttn, menu| SystemSpace::VtsMenu { vts, ttn, menu };
    vec![
        // Type 0: special instructions.
        ("0000000000000000", special(None, Special::Nop)),
        ("0001000000000008", special(None, Special::Goto { line: 8 })),
        (
            "00910003ff000005",
            special(cond(And, Gprm(3), Imm(0xff00)), Special::Goto { line: 5 }),
        ),
        (
            "0021008100000003",
            special(cond(Eq, Sprm(1), Gprm(0)), Special::Goto { line: 3 }),
        ),
        (
            "00a2000100030000",
            special(cond(Eq, Gprm(1), Imm(3)), Special::Break),
        ),
        (
            "0003000000000305",
            special(None, Special::SetTmpPml { level: 3, line: 5 }),
        ),
        // Type 1: links.
        (
            "2001000000000401",
            link(Link::Sub(sub(LinkSubOp::TopCell, 1))),
        ),
        (
            "2001000000000010",
            link(Link::Sub(sub(LinkSubOp::Resume, 0))),
        ),
        ("2004000000000003", link(Link::LinkPgcn { pgcn: 3 })),
        (
            "20c4000300110003",
            Command::Link {
                cond: cond(Ge, Gprm(3), Imm(17)),
                link: Link::LinkPgcn { pgcn: 3 },
            },
        ),
        (
            "2005000000000c05",
            link(Link::LinkPttn { pttn: 5, button: 3 }),
        ),
        (
            "2006000000000402",
            link(Link::LinkPgn { pgn: 2, button: 1 }),
        ),
        ("2007000000000403", link(Link::LinkCn { cn: 3, button: 1 })),
        // Type 1: jumps and calls.
        ("3001000000000000", jump(Jump::Exit)),
        ("3002000000010000", jump(Jump::JumpTt { ttn: 1 })),
        ("3003000000020000", jump(Jump::JumpVtsTt { ttn: 2 })),
        (
            "3005000300040000",
            jump(Jump::JumpVtsPtt { ttn: 4, pttn: 3 }),
        ),
        (
            "3006000000000000",
            jump(Jump::JumpSs {
                target: SystemSpace::FirstPlay,
            }),
        ),
        (
            "3006000000420000",
            jump(Jump::JumpSs {
                target: SystemSpace::VmgMenu { menu: 2 },
            }),
        ),
        (
            "3006000101830000",
            jump(Jump::JumpSs {
                target: vts_menu(1, 1, 3),
            }),
        ),
        (
            "3006000500c00000",
            jump(Jump::JumpSs {
                target: SystemSpace::VmgPgc { pgcn: 5 },
            }),
        ),
        (
            "3008000001870000",
            jump(Jump::CallSs {
                target: vts_menu(0, 0, 7),
                rsm_cell: 1,
            }),
        ),
        (
            "3008000002000000",
            jump(Jump::CallSs {
                target: SystemSpace::FirstPlay,
                rsm_cell: 2,
            }),
        ),
        (
            "3022000000010003",
            Command::Jump {
                cond: cond(Eq, Gprm(0), Gprm(3)),
                jump: Jump::JumpTt { ttn: 1 },
            },
        ),
    ]
}

#[test]
fn every_family_decodes_as_expected() {
    for (hex, expected) in table() {
        let got = decode(raw(hex));
        assert_eq!(got, expected, "{hex} decoded as {got}");
    }
}

#[test]
fn every_link_sub_instruction_code() {
    let codes = [
        (0, LinkSubOp::NoLink),
        (1, LinkSubOp::TopCell),
        (2, LinkSubOp::NextCell),
        (3, LinkSubOp::PrevCell),
        (5, LinkSubOp::TopProgram),
        (6, LinkSubOp::NextProgram),
        (7, LinkSubOp::PrevProgram),
        (9, LinkSubOp::TopPgc),
        (10, LinkSubOp::NextPgc),
        (11, LinkSubOp::PrevPgc),
        (12, LinkSubOp::GoUpPgc),
        (13, LinkSubOp::TailPgc),
        (16, LinkSubOp::Resume),
    ];
    for (code, op) in codes {
        let bytes = [0x20, 0x01, 0, 0, 0, 0, 0x08, code];
        assert_eq!(
            decode(bytes),
            link(Link::Sub(sub(op, 2))),
            "link code {code}"
        );
    }
    for reserved in [4u8, 8, 14, 15, 17, 31] {
        let bytes = [0x20, 0x01, 0, 0, 0, 0, 0, reserved];
        assert!(
            matches!(decode(bytes), Command::Unknown { .. }),
            "link code {reserved}"
        );
    }
}

#[test]
fn reserved_patterns_are_unknown_and_keep_raw_bytes() {
    for hex in [
        "0004000000000000", // special sub-operation 4
        "2002000000000000", // link selector 2
        "2000000000000000", // type 1 link without a link
        "3004000000000000", // jump sub-operation 4
        "5500000000000000", // system set 5
        "6c00000100000000", // set operator 12
        "e000000000000000", // type 7
    ] {
        let bytes = raw(hex);
        assert_eq!(
            decode(bytes),
            Command::Unknown {
                raw: RawBytes(bytes)
            },
            "{hex}"
        );
    }
    // Decoding is total: every first byte, with noisy operands, decodes.
    for b0 in 0..=255u8 {
        for b1 in [0x00, 0x5a, 0xff] {
            let _ = decode([b0, b1, 0xff, 0x81, 0x9f, 0xc3, 0xff, 0x1f]).to_string();
        }
    }
}
