//! Evaluation of command lists: conditions, sets, system sets, Goto/Break,
//! ending in an optional transfer of control (link or jump).

use super::command_ast::*;
use super::registers::{Registers, sprm};
use super::state::Rng;
use super::vm_command::VmCommand;

/// How a command list ended when it hands control elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Link(Link),
    Jump(Jump),
}

enum Step {
    Next,
    Goto(u8),
    Break,
    Transfer(Transfer),
}

/// Upper bound of commands evaluated in one list run (Goto loops); a list
/// that reaches it ends as if it ran off its end, as in libdvdnav.
const LIST_BUDGET: usize = 100_000;

/// The event's shared command budget ran out in the middle of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetSpent;

/// Runs `commands` from the first line, taking one unit of `budget` (the
/// per-event allowance shared by every list) per command. Returns the
/// transfer that ended the list, or `None` when it ran off the end or hit
/// Break; `Err` when `budget` ran out first.
pub fn run_commands(
    commands: &[VmCommand],
    regs: &mut Registers,
    rng: &mut Rng,
    budget: &mut usize,
) -> Result<Option<Transfer>, BudgetSpent> {
    let mut line = 0usize;
    for _ in 0..LIST_BUDGET {
        let Some(command) = commands.get(line) else {
            return Ok(None);
        };
        *budget = budget.checked_sub(1).ok_or(BudgetSpent)?;
        match execute(&command.decoded, regs, rng) {
            Step::Next => line += 1,
            // Goto 0 behaves as "next line", as in libdvdnav.
            Step::Goto(0) => line += 1,
            Step::Goto(n) => line = usize::from(n) - 1,
            Step::Break => return Ok(None),
            Step::Transfer(t) => return Ok(Some(t)),
        }
    }
    Ok(None)
}

fn holds(cond: &Option<Condition>, regs: &Registers) -> bool {
    let Some(c) = cond else { return true };
    let (l, r) = (regs.read(c.lhs), regs.read(c.rhs));
    match c.cmp {
        CompareOp::And => l & r != 0,
        CompareOp::Eq => l == r,
        CompareOp::Ne => l != r,
        CompareOp::Ge => l >= r,
        CompareOp::Gt => l > r,
        CompareOp::Le => l <= r,
        CompareOp::Lt => l < r,
    }
}

fn link_step(link: Option<Link>) -> Step {
    link.map_or(Step::Next, |l| Step::Transfer(Transfer::Link(l)))
}

fn execute(command: &Command, regs: &mut Registers, rng: &mut Rng) -> Step {
    match command {
        Command::Special { cond, special } if holds(cond, regs) => match *special {
            Special::Nop => Step::Next,
            Special::Goto { line } => Step::Goto(line),
            Special::Break => Step::Break,
            // Fixed parental level, no UI: the new level is simply accepted.
            Special::SetTmpPml { level, line } => {
                regs.set_sprm(sprm::PARENTAL_LEVEL, u16::from(level));
                Step::Goto(line)
            }
        },
        Command::Link { cond, link } if holds(cond, regs) => Step::Transfer(Transfer::Link(*link)),
        Command::Jump { cond, jump } if holds(cond, regs) => Step::Transfer(Transfer::Jump(*jump)),
        Command::SetSystem { cond, set, link } if holds(cond, regs) => {
            set_system(set, regs);
            link_step(*link)
        }
        Command::Set { cond, set, link } if holds(cond, regs) => {
            apply_set(set, regs, rng);
            link_step(*link)
        }
        Command::SetCompareLink { set, cond, link } => {
            apply_set(set, regs, rng);
            sub_link_if(holds(cond, regs), *link)
        }
        Command::CompareSetLink { cond, set, link } => {
            let ok = holds(cond, regs);
            if ok {
                apply_set(set, regs, rng);
            }
            sub_link_if(ok, *link)
        }
        Command::CompareSetAlwaysLink { cond, set, link } => {
            if holds(cond, regs) {
                apply_set(set, regs, rng);
            }
            sub_link_if(true, *link)
        }
        // Condition false, or an unknown command: skipped like a no-op.
        _ => Step::Next,
    }
}

fn sub_link_if(ok: bool, link: LinkSub) -> Step {
    if ok {
        Step::Transfer(Transfer::Link(Link::Sub(link)))
    } else {
        Step::Next
    }
}

/// Applies an arithmetic set. Results saturate at 0 and 0xffff; division
/// or modulo by zero gives 0xffff; `rnd(n)` gives 1..=n (1 for n = 0).
fn apply_set(set: &Option<SetOperation>, regs: &mut Registers, rng: &mut Rng) {
    let Some(s) = set else { return };
    let g = usize::from(s.gprm);
    let (a, b) = (u32::from(regs.gprm(g)), u32::from(regs.read(s.value)));
    let result = match s.set {
        SetOp::Mov => b,
        SetOp::Swap => {
            if let Operand::Gprm(other) = s.value {
                regs.set_gprm(usize::from(other), a as u16);
            }
            b
        }
        SetOp::Add => (a + b).min(0xffff),
        SetOp::Sub => a.saturating_sub(b),
        SetOp::Mul => (a * b).min(0xffff),
        SetOp::Div => a.checked_div(b).unwrap_or(0xffff),
        SetOp::Mod => a.checked_rem(b).unwrap_or(0xffff),
        SetOp::Rnd => 1 + rng.below(u64::from(b)) as u32,
        SetOp::And => a & b,
        SetOp::Or => a | b,
        SetOp::Xor => a ^ b,
    };
    regs.set_gprm(g, result as u16);
}

fn set_system(set: &SetSystem, regs: &mut Registers) {
    match *set {
        SetSystem::SetStn {
            audio,
            subpicture,
            angle,
        } => {
            for (n, value) in [
                (sprm::AUDIO, audio),
                (sprm::SUBPICTURE, subpicture),
                (sprm::ANGLE, angle),
            ] {
                if let Some(v) = value {
                    regs.set_sprm(n, regs.read(v));
                }
            }
        }
        SetSystem::SetNvTimer { seconds, pgcn } => {
            regs.set_sprm(sprm::NAV_TIMER, regs.read(seconds));
            regs.set_sprm(sprm::NAV_TIMER_PGCN, pgcn);
        }
        SetSystem::SetGprmMode {
            gprm,
            counter,
            value,
        } => {
            let v = regs.read(value);
            regs.set_gprm_mode(usize::from(gprm), counter, v);
        }
        SetSystem::SetAudioMix { value } => regs.set_sprm(sprm::AUDIO_MIX, regs.read(value)),
        // Only the button number bits (15..10) are meaningful in SPRM 8.
        SetSystem::SetButton { value } => {
            regs.set_sprm(sprm::HIGHLIGHT_BUTTON, regs.read(value) & 0xfc00)
        }
    }
}
