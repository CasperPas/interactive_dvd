//! PCI (presentation control information) of a NAV pack: VOBU times and the
//! highlight information (HLI) that defines menu buttons.
//!
//! Decoded: highlight status and times, button groups and their display
//! types, counts, forced select/action, the button colour table (selection
//! and action colours per colour group) and the button table of every group.

use serde::Serialize;

use crate::model::Command;

/// Offsets inside the PCI payload (after the substream id byte).
const HLI: usize = 0x60;
const COLOR_TABLE: usize = 0x76;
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
    /// Buttons of every group: `groups[g]` holds `button_count` entries of
    /// group `g + 1` (the table is split evenly between the groups).
    pub groups: Vec<Vec<PciButton>>,
    /// Colour table: `color_table[n - 1]` is `[selection, action]` for
    /// colour group `n`. Each word holds four colour indices in the top 16
    /// bits and four contrasts in the low 16 bits, pixel code 3 first.
    pub color_table: [[u32; 2]; 3],
}

impl Highlight {
    /// Index into [`Highlight::groups`] of the group meant for full-frame
    /// display (display type bit 2, "normal"; bits 1 and 0 are letterbox and
    /// pan-scan); the first group when no group says so.
    pub fn display_group(&self) -> usize {
        let count = usize::from(self.group_count).clamp(1, 3);
        (0..count)
            .find(|&g| self.group_display_types[g] & 0x04 != 0)
            .unwrap_or(0)
            .min(self.groups.len().saturating_sub(1))
    }

    /// Buttons of the group chosen by [`Highlight::display_group`].
    pub fn display_buttons(&self) -> &[PciButton] {
        self.groups
            .get(self.display_group())
            .map_or(&self.buttons, |g| g)
    }

    /// The HLI without its status, for comparing consecutive VOBUs.
    pub fn same_content(&self, other: &Highlight) -> bool {
        Highlight {
            status: other.status,
            ..self.clone()
        } == *other
    }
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
    let group_count = ((mode >> 12) & 0x03) as u8;
    let per_group = MAX_BUTTONS / usize::from(group_count).clamp(1, 3);
    let count = usize::from(button_count).min(per_group);
    let groups = (0..usize::from(group_count).clamp(1, 3))
        .map(|g| {
            (0..count)
                .map(|i| {
                    let at = BUTTON_TABLE + (g * per_group + i) * BUTTON_ENTRY;
                    parse_button(d.get(at..at + BUTTON_ENTRY)?)
                })
                .collect::<Option<Vec<_>>>()
        })
        .collect::<Option<Vec<_>>>()?;
    let mut color_table = [[0u32; 2]; 3];
    for (n, entry) in color_table.iter_mut().enumerate() {
        *entry = [
            u32_at(d, COLOR_TABLE + n * 8)?,
            u32_at(d, COLOR_TABLE + n * 8 + 4)?,
        ];
    }
    Some(Highlight {
        status,
        start_ptm: u32_at(d, HLI + 0x02)?,
        end_ptm: u32_at(d, HLI + 0x06)?,
        button_select_end_ptm: u32_at(d, HLI + 0x0A)?,
        group_count,
        group_display_types: [
            ((mode >> 8) & 7) as u8,
            ((mode >> 4) & 7) as u8,
            (mode & 7) as u8,
        ],
        button_offset: *d.get(HLI + 0x10)?,
        button_count,
        numeric_select_count: *d.get(HLI + 0x12)?,
        // Button numbers are six bits wide; the upper bits are reserved.
        forced_select: *d.get(HLI + 0x14)? & 0x3f,
        forced_action: *d.get(HLI + 0x15)? & 0x3f,
        buttons: groups[0].clone(),
        groups,
        color_table,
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
