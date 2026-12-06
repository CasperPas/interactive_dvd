//! Shared builders for the decode table tests.
#![allow(dead_code)]

use dvd_core::vm::*;

pub fn raw(hex: &str) -> [u8; 8] {
    VmCommand::from_hex(hex).expect("valid hex").raw
}

pub fn link(l: Link) -> Command {
    Command::Link {
        cond: None,
        link: l,
    }
}

pub fn jump(j: Jump) -> Command {
    Command::Jump {
        cond: None,
        jump: j,
    }
}

pub fn set(set: SetOp, gprm: u8, value: Operand) -> Option<SetOperation> {
    Some(SetOperation { set, gprm, value })
}

pub fn sys(s: SetSystem) -> Command {
    Command::SetSystem {
        cond: None,
        set: s,
        link: None,
    }
}

pub fn cond(cmp: CompareOp, lhs: Operand, rhs: Operand) -> Option<Condition> {
    Some(Condition { cmp, lhs, rhs })
}

pub fn sub(link: LinkSubOp, button: u8) -> LinkSub {
    LinkSub { link, button }
}
