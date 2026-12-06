//! PCI (presentation control information) of a NAV pack: VOBU times and the
//! highlight information (HLI) that defines menu buttons.
//!
//! Only what navigation needs is decoded: highlight status and times,
//! button groups, counts, forced select/action and the button table. The
//! button colour table is left to the subpicture renderer.

use serde::Serialize;

use crate::model::Command;

/// Offsets inside the PCI payload (after the substream id byte).
const HLI: usize = 0x60;
const BUTTON_TABLE: usize = 0x8E;
const BUTTON_ENTRY: usize = 18;
const MAX_BUTTONS: usize = 36;

/// Decoded PCI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pci {
    pub nav_pack_sector: u32,
    pub vobu_start_ptm: u32,
    pub vobu_end_ptm: u32,
    /// `None` when the HLI status says "no highlight information".
    pub highlight: Option<Highlight>,
}

/// Highlight information of one VOBU.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Highlight {
    /// 1 new, 2 same as the previous VOBU, 3 same except commands.
    pub status: u8,
    pub start_ptm: u32,
    pub end_ptm: u32,
    pub button_select_end_ptm: u32,
    /// Number of button groups (1..3) and each group's display type.
    pub group_count: u8,
    pub group_display_types: [u8; 3],
    /// Offset added to button numbers shown to the user.
    pub button_offset: u8,
    pub button_count: u8,
    pub numeric_select_count: u8,
    pub forced_select: u8,
    pub forced_action: u8,
    /// The first `button_count` entries of the table (button group 1, the
    /// entries libdvdnav uses).
    pub buttons: Vec<PciButton>,
}

/// One button table entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PciButton {
    pub color_group: u8,
    pub x_start: u16,
    pub x_end: u16,
    pub y_start: u16,
    pub y_end: u16,
    /// Auto-action mode 1: selecting the button activates it.
    pub auto_action: bool,
    pub up: u8,
    pub down: u8,
    pub left: u8,
    pub right: u8,
    pub command: Command,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// Decodes a PCI payload; `None` if it is too short.
pub fn parse_pci(d: &[u8]) -> Option<Pci> {
    let status = (u16_at(d, HLI)? & 0x03) as u8;
    let highlight = if status == 0 {
        None
    } else {
        Some(parse_highlight(d, status)?)
    };
    Some(Pci {
        nav_pack_sector: u32_at(d, 0)?,
        vobu_start_ptm: u32_at(d, 0x0C)?,
        vobu_end_ptm: u32_at(d, 0x10)?,
        highlight,
    })
}

fn parse_highlight(d: &[u8], status: u8) -> Option<Highlight> {
    let mode = u16_at(d, HLI + 0x0E)?;
    let button_count = *d.get(HLI + 0x11)?;
    let count = usize::from(button_count).min(MAX_BUTTONS);
    let buttons = (0..count)
        .map(|i| {
            parse_button(
                d.get(BUTTON_TABLE + i * BUTTON_ENTRY..)?
                    .get(..BUTTON_ENTRY)?,
            )
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Highlight {
        status,
        start_ptm: u32_at(d, HLI + 0x02)?,
        end_ptm: u32_at(d, HLI + 0x06)?,
        button_select_end_ptm: u32_at(d, HLI + 0x0A)?,
        group_count: ((mode >> 12) & 0x03) as u8,
        group_display_types: [
            ((mode >> 8) & 7) as u8,
            ((mode >> 4) & 7) as u8,
            (mode & 7) as u8,
        ],
        button_offset: *d.get(HLI + 0x10)?,
        button_count,
        numeric_select_count: *d.get(HLI + 0x12)?,
        forced_select: *d.get(HLI + 0x14)?,
        forced_action: *d.get(HLI + 0x15)?,
        buttons,
    })
}

fn parse_button(b: &[u8]) -> Option<PciButton> {
    let ten_bits = |hi: u8, lo: u8, shift_hi: u32| -> u16 {
        (u16::from(hi) << shift_hi | u16::from(lo) >> (8 - shift_hi)) & 0x3ff
    };
    Some(PciButton {
        color_group: b[0] >> 6,
        x_start: ten_bits(b[0] & 0x3f, b[1], 4),
        x_end: (u16::from(b[1] & 0x03) << 8) | u16::from(b[2]),
        y_start: ten_bits(b[3] & 0x3f, b[4], 4),
        y_end: (u16::from(b[4] & 0x03) << 8) | u16::from(b[5]),
        auto_action: b[3] >> 6 == 1,
        up: b[6] & 0x3f,
        down: b[7] & 0x3f,
        left: b[8] & 0x3f,
        right: b[9] & 0x3f,
        command: Command(b.get(10..18)?.try_into().ok()?),
    })
}
