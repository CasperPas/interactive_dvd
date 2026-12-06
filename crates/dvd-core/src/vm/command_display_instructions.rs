//! Disassembly of the instruction parts: links, jumps and calls, system
//! sets and arithmetic sets (style as in [`super::command_display`]).

use std::fmt::{self, Display, Formatter};

use super::command_ast::*;

fn button_suffix(f: &mut Formatter<'_>, button: u8) -> fmt::Result {
    if button != 0 {
        write!(f, " (button {button})")
    } else {
        Ok(())
    }
}

impl Display for LinkSub {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let name = match self.link {
            LinkSubOp::NoLink => "LinkNoLink",
            LinkSubOp::TopCell => "LinkTopC",
            LinkSubOp::NextCell => "LinkNextC",
            LinkSubOp::PrevCell => "LinkPrevC",
            LinkSubOp::TopProgram => "LinkTopPG",
            LinkSubOp::NextProgram => "LinkNextPG",
            LinkSubOp::PrevProgram => "LinkPrevPG",
            LinkSubOp::TopPgc => "LinkTopPGC",
            LinkSubOp::NextPgc => "LinkNextPGC",
            LinkSubOp::PrevPgc => "LinkPrevPGC",
            LinkSubOp::GoUpPgc => "LinkGoUpPGC",
            LinkSubOp::TailPgc => "LinkTailPGC",
            LinkSubOp::Resume => "RSM",
        };
        f.write_str(name)?;
        button_suffix(f, self.button)
    }
}

impl Display for Link {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Link::Sub(sub) => sub.fmt(f),
            Link::LinkPgcn { pgcn } => write!(f, "LinkPGCN {pgcn}"),
            Link::LinkPttn { pttn, button } => {
                write!(f, "LinkPTTN {pttn}")?;
                button_suffix(f, *button)
            }
            Link::LinkPgn { pgn, button } => {
                write!(f, "LinkPGN {pgn}")?;
                button_suffix(f, *button)
            }
            Link::LinkCn { cn, button } => {
                write!(f, "LinkCN {cn}")?;
                button_suffix(f, *button)
            }
        }
    }
}

impl Display for SystemSpace {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            SystemSpace::FirstPlay => write!(f, "FP"),
            SystemSpace::VmgMenu { menu } => write!(f, "VMGM (menu {menu})"),
            SystemSpace::VtsMenu { vts, ttn, menu } => {
                write!(f, "VTSM (vts {vts}, title {ttn}, menu {menu})")
            }
            SystemSpace::VmgPgc { pgcn } => write!(f, "VMGM (pgc {pgcn})"),
        }
    }
}

impl Display for Jump {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Jump::Exit => write!(f, "Exit"),
            Jump::JumpTt { ttn } => write!(f, "JumpTT {ttn}"),
            Jump::JumpVtsTt { ttn } => write!(f, "JumpVTS_TT {ttn}"),
            Jump::JumpVtsPtt { ttn, pttn } => write!(f, "JumpVTS_PTT {ttn}:{pttn}"),
            Jump::JumpSs { target } => write!(f, "JumpSS {target}"),
            Jump::CallSs { target, rsm_cell } => write!(f, "CallSS {target}, rsm_cell {rsm_cell}"),
        }
    }
}

impl Display for SetSystem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            SetSystem::SetStn {
                audio,
                subpicture,
                angle,
            } => {
                write!(f, "SetSTN")?;
                for (name, v) in [
                    ("audio", audio),
                    ("subpicture", subpicture),
                    ("angle", angle),
                ] {
                    if let Some(v) = v {
                        write!(f, " {name}={v}")?;
                    }
                }
                Ok(())
            }
            SetSystem::SetNvTimer { seconds, pgcn } => {
                write!(f, "SetNVTMR {seconds}s -> pgc {pgcn}")
            }
            SetSystem::SetGprmMode {
                gprm,
                counter,
                value,
            } => {
                let mode = if *counter { "counter" } else { "register" };
                write!(f, "SetGPRMMD g[{gprm}] = {value} ({mode})")
            }
            SetSystem::SetAudioMix { value } => write!(f, "SetAMXMD {value}"),
            SetSystem::SetButton { value } => write!(f, "SetHL_BTNN {value}"),
        }
    }
}

impl Display for SetOperation {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (g, v) = (self.gprm, self.value);
        match self.set {
            SetOp::Mov => write!(f, "g[{g}] = {v}"),
            SetOp::Swap => write!(f, "g[{g}] <-> {v}"),
            SetOp::Add => write!(f, "g[{g}] += {v}"),
            SetOp::Sub => write!(f, "g[{g}] -= {v}"),
            SetOp::Mul => write!(f, "g[{g}] *= {v}"),
            SetOp::Div => write!(f, "g[{g}] /= {v}"),
            SetOp::Mod => write!(f, "g[{g}] %= {v}"),
            SetOp::Rnd => write!(f, "g[{g}] = rnd({v})"),
            SetOp::And => write!(f, "g[{g}] &= {v}"),
            SetOp::Or => write!(f, "g[{g}] |= {v}"),
            SetOp::Xor => write!(f, "g[{g}] ^= {v}"),
        }
    }
}
