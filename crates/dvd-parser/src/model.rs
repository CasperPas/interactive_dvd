//! Typed view of a parsed DVD-Video disc.
//!
//! The structures mirror the IFO tables closely: numbers keep their on-disc
//! meaning (1-based PGC, program and cell numbers; sectors relative to their
//! VOB set) so later stages can follow the navigation data exactly.
//! Everything derives `Serialize` for the `inspect --json` dump, and
//! `PartialEq` so two parses of the same disc can be compared.

mod pgc_model;
mod stream_attribute_model;

use serde::Serialize;

pub use crate::ifo::bcd_time::{BcdTime, FrameRate};
pub use pgc_model::*;
pub use stream_attribute_model::*;

/// A whole disc: the video manager and every title set it lists.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Disc {
    pub vmg: Vmg,
    /// Title sets in order; `title_sets[0]` is `VTS_01`.
    pub title_sets: Vec<TitleSet>,
    /// Recoverable oddities met while parsing (backup IFO used, and so on).
    pub warnings: Vec<String>,
}

/// Video manager (`VIDEO_TS.IFO`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Vmg {
    pub header: VmgHeader,
    pub first_play_pgc: Option<Pgc>,
    /// Title search pointer table (TT_SRPT): one entry per disc title.
    pub titles: Vec<TitleInfo>,
    /// Menu PGCs by language (VMGM PGCI_UT).
    pub menus: Option<MenuPgcTable>,
    /// Parental management masks (PTL_MAIT).
    pub parental_management: Option<ParentalManagement>,
    /// Stream attributes of each title set (VTS_ATRT).
    pub title_set_attributes: Vec<TitleSetAttributes>,
    /// Cell address table of `VIDEO_TS.VOB` (VMGM C_ADT).
    pub menu_cell_addresses: Vec<CellAddress>,
    /// VOBU start sectors of `VIDEO_TS.VOB` (VMGM VOBU_ADMAP).
    pub menu_vobu_addresses: Vec<u32>,
    pub menu_streams: MenuStreamAttributes,
}

/// Fixed fields of the VMGI_MAT header.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VmgHeader {
    pub last_sector_of_vmg: u32,
    pub last_sector_of_ifo: u32,
    pub version: u16,
    pub category: u32,
    pub volume_count: u16,
    pub volume_number: u16,
    pub side_id: u8,
    pub title_set_count: u16,
    pub provider_id: String,
    pub pos_code: u64,
    pub header_end_byte: u32,
    pub menu_vob_start_sector: u32,
}

/// One TT_SRPT entry: a disc-level title and where it lives.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TitleInfo {
    /// Raw title playback type byte (UOP and jump/link flags).
    pub playback_type: u8,
    /// Bit 6 of the playback type: the title spans several PGCs or is random.
    pub multi_or_random_pgc: bool,
    pub angle_count: u8,
    pub chapter_count: u16,
    pub parental_mask: u16,
    pub title_set: u8,
    pub vts_title_number: u8,
    pub title_set_start_sector: u32,
}

/// A title set (`VTS_nn_0.IFO`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TitleSet {
    pub number: u8,
    pub header: VtsHeader,
    /// PTT_SRPT: `parts_of_title[vts_ttn - 1]` lists that title's chapters.
    pub parts_of_title: Vec<Vec<PartOfTitle>>,
    /// Title PGCs (VTS_PGCIT); PGC number `n` is `title_pgcs[n - 1]`.
    pub title_pgcs: Vec<PgcEntry>,
    /// Menu PGCs by language (VTSM PGCI_UT).
    pub menus: Option<MenuPgcTable>,
    /// Time maps per title PGC (VTS_TMAPT); empty when the table is absent.
    pub time_maps: Vec<TimeMap>,
    pub menu_cell_addresses: Vec<CellAddress>,
    pub menu_vobu_addresses: Vec<u32>,
    pub title_cell_addresses: Vec<CellAddress>,
    pub title_vobu_addresses: Vec<u32>,
    pub menu_streams: MenuStreamAttributes,
    pub title_streams: TitleStreamAttributes,
}

/// Fixed fields of the VTSI_MAT header.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VtsHeader {
    pub last_sector_of_vts: u32,
    pub last_sector_of_ifo: u32,
    pub version: u16,
    pub category: u32,
    pub header_end_byte: u32,
    pub menu_vob_start_sector: u32,
    pub title_vob_start_sector: u32,
}

/// One chapter (part of title): a program inside a PGC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PartOfTitle {
    pub pgc_number: u16,
    pub program_number: u16,
}

/// One C_ADT entry: the sector range of a (VOB ID, Cell ID) unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CellAddress {
    pub vob_id: u16,
    pub cell_id: u8,
    pub first_sector: u32,
    pub last_sector: u32,
}

/// One VTS_TMAP: sectors of VOBUs at fixed time steps through a PGC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TimeMap {
    pub time_unit_seconds: u8,
    pub entries: Vec<TimeMapEntry>,
}

/// One time map entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TimeMapEntry {
    pub sector: u32,
    /// Set when the entry follows a discontinuity in the VOBU sequence.
    pub discontinuity: bool,
}

/// PTL_MAIT: per-country parental masks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParentalManagement {
    pub title_set_count: u16,
    pub countries: Vec<ParentalCountry>,
}

/// Parental masks of one country.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParentalCountry {
    pub country_code: String,
    /// `levels[l - 1]` holds the masks for parental level `l` (1..=8): index 0
    /// is the video manager, index `n` is title set `n`.
    pub levels: Vec<Vec<u16>>,
}
