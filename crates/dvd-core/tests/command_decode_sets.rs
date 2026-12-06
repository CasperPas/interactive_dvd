//! Decode table, sets: system sets, arithmetic sets and the compound
//! compare-set-link forms.

mod decode_helpers;

use CompareOp::*;
use Operand::{Gprm, Imm};
use decode_helpers::*;
use dvd_core::vm::*;

fn table() -> Vec<(&'static str, Command)> {
    vec![
        // Type 2: system sets.
        (
            "5100008182000000",
            sys(SetSystem::SetStn {
                audio: Some(Imm(1)),
                subpicture: Some(Imm(2)),
                angle: None,
            }),
        ),
        (
            "4100000000830000",
            sys(SetSystem::SetStn {
                audio: None,
                subpicture: None,
                angle: Some(Gprm(3)),
            }),
        ),
        (
            "5200001e00030000",
            sys(SetSystem::SetNvTimer {
                seconds: Imm(30),
                pgcn: 3,
            }),
        ),
        (
            "5300000a00810000",
            sys(SetSystem::SetGprmMode {
                gprm: 1,
                counter: true,
                value: Imm(10),
            }),
        ),
        (
            "4300000200020000",
            sys(SetSystem::SetGprmMode {
                gprm: 2,
                counter: false,
                value: Gprm(2),
            }),
        ),
        (
            "5400000000050000",
            sys(SetSystem::SetAudioMix { value: Imm(5) }),
        ),
        (
            "5600000004000000",
            sys(SetSystem::SetButton { value: Imm(1024) }),
        ),
        (
            "4600000000010000",
            sys(SetSystem::SetButton { value: Gprm(1) }),
        ),
        (
            "5604000004000003",
            Command::SetSystem {
                cond: None,
                set: SetSystem::SetButton { value: Imm(1024) },
                link: Some(Link::LinkPgcn { pgcn: 3 }),
            },
        ),
        // Type 3: set, optional condition and link.
        (
            "7100000520000000",
            Command::Set {
                cond: None,
                set: set(SetOp::Mov, 5, Imm(0x2000)),
                link: None,
            },
        ),
        (
            "6100000500030000",
            Command::Set {
                cond: None,
                set: set(SetOp::Mov, 5, Gprm(3)),
                link: None,
            },
        ),
        (
            "6200000100020000",
            Command::Set {
                cond: None,
                set: set(SetOp::Swap, 1, Gprm(2)),
                link: None,
            },
        ),
        (
            "7300000100050000",
            Command::Set {
                cond: None,
                set: set(SetOp::Add, 1, Imm(5)),
                link: None,
            },
        ),
        (
            "7400000100050000",
            Command::Set {
                cond: None,
                set: set(SetOp::Sub, 1, Imm(5)),
                link: None,
            },
        ),
        (
            "7500000100050000",
            Command::Set {
                cond: None,
                set: set(SetOp::Mul, 1, Imm(5)),
                link: None,
            },
        ),
        (
            "7600000501000000",
            Command::Set {
                cond: None,
                set: set(SetOp::Div, 5, Imm(256)),
                link: None,
            },
        ),
        (
            "7700000100050000",
            Command::Set {
                cond: None,
                set: set(SetOp::Mod, 1, Imm(5)),
                link: None,
            },
        ),
        (
            "7800000100060000",
            Command::Set {
                cond: None,
                set: set(SetOp::Rnd, 1, Imm(6)),
                link: None,
            },
        ),
        (
            "7900000300ff0000",
            Command::Set {
                cond: None,
                set: set(SetOp::And, 3, Imm(255)),
                link: None,
            },
        ),
        (
            "7a00000100050000",
            Command::Set {
                cond: None,
                set: set(SetOp::Or, 1, Imm(5)),
                link: None,
            },
        ),
        (
            "7b00000100050000",
            Command::Set {
                cond: None,
                set: set(SetOp::Xor, 1, Imm(5)),
                link: None,
            },
        ),
        (
            "71a4020100050007",
            Command::Set {
                cond: cond(Eq, Gprm(2), Imm(7)),
                set: set(SetOp::Mov, 1, Imm(5)),
                link: Some(Link::LinkPgcn { pgcn: 7 }),
            },
        ),
        (
            "6004000000000003",
            Command::Set {
                cond: None,
                set: None,
                link: Some(Link::LinkPgcn { pgcn: 3 }),
            },
        ),
        // Types 4..6: compound compare-set-link forms.
        (
            "91a1000500050001",
            Command::SetCompareLink {
                set: set(SetOp::Mov, 1, Imm(5)),
                cond: cond(Eq, Gprm(1), Imm(5)),
                link: sub(LinkSubOp::TopCell, 0),
            },
        ),
        (
            "b1a1000500050401",
            Command::CompareSetLink {
                cond: cond(Eq, Gprm(1), Imm(5)),
                set: set(SetOp::Mov, 1, Imm(5)),
                link: sub(LinkSubOp::TopCell, 1),
            },
        ),
        (
            "d321000200030009",
            Command::CompareSetAlwaysLink {
                cond: cond(Eq, Gprm(1), Gprm(3)),
                set: set(SetOp::Add, 1, Imm(2)),
                link: sub(LinkSubOp::TopPgc, 0),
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
