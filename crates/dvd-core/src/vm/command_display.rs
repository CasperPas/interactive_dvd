//! Disassembler: one readable line per decoded [`Command`].
//!
//! Style: registers as `g[n]` / `s[n]`, immediates in decimal, conditions in
//! C syntax, compound forms separated by `;`. Used by `inspect` and in test
//! failure messages; not parsed back.

use std::fmt::{self, Display, Formatter};

use super::command_ast::*;

impl Display for Operand {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Operand::Gprm(n) => write!(f, "g[{n}]"),
            Operand::Sprm(n) => write!(f, "s[{n}]"),
            Operand::Imm(v) => write!(f, "{v}"),
        }
    }
}

impl Display for Condition {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let op = match self.cmp {
            CompareOp::And => "&",
            CompareOp::Eq => "==",
            CompareOp::Ne => "!=",
            CompareOp::Ge => ">=",
            CompareOp::Gt => ">",
            CompareOp::Le => "<=",
            CompareOp::Lt => "<",
        };
        write!(f, "if ({} {op} {})", self.lhs, self.rhs)
    }
}

impl Display for Special {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Special::Nop => write!(f, "Nop"),
            Special::Goto { line } => write!(f, "Goto {line}"),
            Special::Break => write!(f, "Break"),
            Special::SetTmpPml { level, line } => write!(f, "SetTmpPML {level}, Goto {line}"),
        }
    }
}

/// Writes `if (..) ` when a condition is present.
fn cond_prefix(f: &mut Formatter<'_>, cond: &Option<Condition>) -> fmt::Result {
    match cond {
        Some(c) => write!(f, "{c} "),
        None => Ok(()),
    }
}

/// `body`, or `if (..) { body }` when a condition guards it.
fn guarded(f: &mut Formatter<'_>, cond: &Option<Condition>, body: &str) -> fmt::Result {
    match cond {
        Some(c) => write!(f, "{c} {{ {body} }}"),
        None => f.write_str(body),
    }
}

fn opt<T: Display>(f: &mut Formatter<'_>, sep: &str, v: &Option<T>) -> fmt::Result {
    match v {
        Some(v) => write!(f, "{sep}{v}"),
        None => Ok(()),
    }
}

impl Display for Command {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Command::Special { cond, special } => {
                cond_prefix(f, cond)?;
                special.fmt(f)
            }
            Command::Link { cond, link } => {
                cond_prefix(f, cond)?;
                link.fmt(f)
            }
            Command::Jump { cond, jump } => {
                cond_prefix(f, cond)?;
                jump.fmt(f)
            }
            Command::SetSystem { cond, set, link } => {
                let body = format!(
                    "{set}{}",
                    link.map(|l| format!("; {l}")).unwrap_or_default()
                );
                guarded(f, cond, &body)
            }
            Command::Set { cond, set, link } => {
                let set = set.map_or_else(|| "Nop".to_owned(), |s| s.to_string());
                let body = format!(
                    "{set}{}",
                    link.map(|l| format!("; {l}")).unwrap_or_default()
                );
                guarded(f, cond, &body)
            }
            Command::SetCompareLink { set, cond, link } => {
                opt(f, "", set)?;
                write!(f, "; ")?;
                cond_prefix(f, cond)?;
                link.fmt(f)
            }
            Command::CompareSetLink { cond, set, link } => {
                cond_prefix(f, cond)?;
                write!(f, "{{ ")?;
                opt(f, "", set)?;
                write!(f, "; {link} }}")
            }
            Command::CompareSetAlwaysLink { cond, set, link } => {
                cond_prefix(f, cond)?;
                write!(f, "{{ ")?;
                opt(f, "", set)?;
                write!(f, " }}; {link}")
            }
            Command::Unknown { raw } => write!(f, "Unknown {raw}"),
        }
    }
}
