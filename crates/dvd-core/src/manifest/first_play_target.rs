//! First-play targets of the structure options and the jump command that
//! reaches each.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::vm::{MenuKind, VmCommand};

/// Where first play jumps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum FirstPlayTarget {
    /// Disc title `ttn`, chapter 1 (JumpTT).
    Title { ttn: u8 },
    /// A VMGM menu by menu id (JumpSS VMGM).
    VmgMenu { menu: u8 },
    /// A menu of title set `vts` by menu id (JumpSS VTSM, title 1).
    VtsMenu { vts: u8, menu: u8 },
    /// VMGM PGC `pgcn` (JumpSS VMGM PGC).
    VmgPgc { pgcn: u16 },
}

impl FirstPlayTarget {
    /// The jump command that reaches the target.
    pub fn command(&self) -> VmCommand {
        VmCommand::new(match *self {
            Self::Title { ttn } => [0x30, 0x02, 0, 0, 0, ttn & 0x7F, 0, 0],
            Self::VmgMenu { menu } => [0x30, 0x06, 0, 0, 0, 0x40 | (menu & 0x0F), 0, 0],
            Self::VtsMenu { vts, menu } => [0x30, 0x06, 0, 1, vts, 0x80 | (menu & 0x0F), 0, 0],
            Self::VmgPgc { pgcn } => {
                let [hi, lo] = pgcn.to_be_bytes();
                [0x30, 0x06, hi & 0x7F, lo, 0, 0xC0, 0, 0]
            }
        })
    }
}

/// Parses `title:<n>`, `menu:vmgm:<menu>`, `menu:vts<n>:<menu>` or
/// `vmgm-pgc:<n>`, where `<menu>` is a menu id (2..7) or one of `title`,
/// `root`, `subpicture`, `audio`, `angle`, `chapter`.
impl FromStr for FirstPlayTarget {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || format!("bad first-play target {s:?}");
        let parts: Vec<&str> = s.split(':').collect();
        match parts.as_slice() {
            ["title", n] => Ok(Self::Title {
                ttn: n.parse().map_err(|_| bad())?,
            }),
            ["vmgm-pgc", n] => Ok(Self::VmgPgc {
                pgcn: n.parse().map_err(|_| bad())?,
            }),
            ["menu", "vmgm", m] => Ok(Self::VmgMenu {
                menu: menu_id(m).ok_or_else(bad)?,
            }),
            ["menu", vts, m] => Ok(Self::VtsMenu {
                vts: vts
                    .strip_prefix("vts")
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(bad)?,
                menu: menu_id(m).ok_or_else(bad)?,
            }),
            _ => Err(bad()),
        }
    }
}

fn menu_id(s: &str) -> Option<u8> {
    let kind = match s {
        "title" => MenuKind::Title,
        "root" => MenuKind::Root,
        "subpicture" => MenuKind::Subpicture,
        "audio" => MenuKind::Audio,
        "angle" => MenuKind::Angle,
        "chapter" => MenuKind::Chapter,
        _ => return s.parse().ok().filter(|id| (2..=7).contains(id)),
    };
    Some(kind.menu_id())
}
