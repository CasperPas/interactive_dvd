//! DSI (data search information) of a NAV pack: which VOB and cell the VOBU
//! belongs to, its elapsed time in the cell, interleaving (ILVU) flags and
//! the angle jump table (SML_AGLI).
//!
//! Offsets are relative to the DSI payload after its substream id byte.

use serde::Serialize;

use crate::ifo::bcd_time::BcdTime;

const DSI_GI_VOBU_END: usize = 0x08;
const DSI_GI_VOB_ID: usize = 0x18;
const DSI_GI_CELL_ID: usize = 0x1B;
const DSI_GI_CELL_ELAPSED: usize = 0x1C;
const SML_PBI: usize = 0x20;
const SML_AGLI: usize = SML_PBI + 148;
const ANGLE_COUNT: usize = 9;

/// Decoded DSI fields needed for extraction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dsi {
    /// Sector of this NAV pack, relative to the VOB set.
    pub nav_pack_sector: u32,
    /// Last sector of the VOBU, relative to the NAV pack.
    pub vobu_end_offset: u32,
    pub vob_id: u16,
    pub cell_id: u8,
    /// Playback time from the cell start to this VOBU.
    pub cell_elapsed: BcdTime,
    pub interleaving: Interleaving,
    /// Seamless angle jump targets, angles 1..=9: (sector offset, size).
    /// Bit 31 of the offset marks a target before this VOBU.
    pub angle_links: [(u32, u16); ANGLE_COUNT],
}

/// SML_PBI flags and addresses of an interleaved unit (ILVU).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Interleaving {
    /// VOBU is in a PREU (pre-unit before an interleaved block).
    pub preu: bool,
    /// VOBU is part of an interleaved unit.
    pub ilvu: bool,
    pub unit_start: bool,
    pub unit_end: bool,
    /// Last sector of this ILVU, relative to the NAV pack.
    pub ilvu_end_offset: u32,
    /// First sector of the next ILVU of the same angle, relative to the NAV pack.
    pub next_ilvu_start: u32,
    pub next_ilvu_size: u16,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// Decodes a DSI payload; `None` if it is too short.
pub fn parse_dsi(d: &[u8]) -> Option<Dsi> {
    let category = u16_at(d, SML_PBI)?;
    let mut angle_links = [(0u32, 0u16); ANGLE_COUNT];
    for (i, link) in angle_links.iter_mut().enumerate() {
        let at = SML_AGLI + i * 6;
        *link = (u32_at(d, at)?, u16_at(d, at + 4)?);
    }
    Some(Dsi {
        nav_pack_sector: u32_at(d, 0x04)?,
        vobu_end_offset: u32_at(d, DSI_GI_VOBU_END)?,
        vob_id: u16_at(d, DSI_GI_VOB_ID)?,
        cell_id: *d.get(DSI_GI_CELL_ID)?,
        cell_elapsed: BcdTime::from_bytes(
            d.get(DSI_GI_CELL_ELAPSED..DSI_GI_CELL_ELAPSED + 4)?
                .try_into()
                .ok()?,
        ),
        interleaving: Interleaving {
            preu: category & 0x8000 != 0,
            ilvu: category & 0x4000 != 0,
            unit_start: category & 0x2000 != 0,
            unit_end: category & 0x1000 != 0,
            ilvu_end_offset: u32_at(d, SML_PBI + 2)?,
            next_ilvu_start: u32_at(d, SML_PBI + 6)?,
            next_ilvu_size: u16_at(d, SML_PBI + 10)?,
        },
        angle_links,
    })
}
