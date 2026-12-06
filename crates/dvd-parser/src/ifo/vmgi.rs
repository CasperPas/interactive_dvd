//! Video manager information (`VIDEO_TS.IFO`).
//!
//! VMGI_MAT fields used here: identifier 0x00, last sectors 0x0C / 0x1C,
//! version 0x20, category 0x22, volume info 0x26..0x2A, title set count 0x3E,
//! provider id 0x40, POS code 0x60, header end 0x80, first-play PGC byte
//! offset 0x84, menu VOB start 0xC0, then sector pointers to TT_SRPT 0xC4,
//! VMGM PGCI_UT 0xC8, PTL_MAIT 0xCC, VTS_ATRT 0xD0, VMGM C_ADT 0xD8 and
//! VMGM VOBU_ADMAP 0xDC; menu stream attributes at 0x100.

use super::byte_reader::ByteReader;
use super::cell_address_table::{parse_cell_address_table, parse_vobu_address_map};
use super::parental_management::parse_parental_management;
use super::pgc::parse_pgc;
use super::pgc_table::parse_pgci_ut;
use super::stream_attributes::{TITLE_PART_OFFSET, parse_menu_streams, parse_title_streams};
use super::table_header::{read_table_header, table_end, table_start};
use crate::error::Result;
use crate::model::{TitleInfo, TitleSetAttributes, Vmg, VmgHeader};

/// Identifier at the start of every `VIDEO_TS.IFO`.
pub const VMG_IDENTIFIER: &[u8; 12] = b"DVDVIDEO-VMG";
const TITLE_ENTRY_SIZE: usize = 12;
/// VTS_ATR records hold the attribute block from this offset.
const VTS_ATR_ATTRIBUTE_BASE: usize = 8;

/// Parses a whole `VIDEO_TS.IFO` (or `.BUP`) held in `r`.
pub fn parse_vmg(r: &ByteReader<'_>) -> Result<Vmg> {
    if r.at(0)?.bytes(12)? != VMG_IDENTIFIER {
        return Err(r.invalid("missing DVDVIDEO-VMG identifier"));
    }
    let header = parse_header(r)?;
    let first_play_pgc = match r.at(0x84)?.u32()? as usize {
        0 => None,
        offset => Some(parse_pgc(r, offset)?),
    };
    let titles = match table_start(r, 0xC4)? {
        Some(start) => parse_title_table(r, start)?,
        None => return Err(r.at(0xC4)?.invalid("VMG has no title search pointer table")),
    };
    Ok(Vmg {
        header,
        first_play_pgc,
        titles,
        menus: parse_pgci_ut(r, 0xC8)?,
        parental_management: parse_parental_management(r, 0xCC)?,
        title_set_attributes: parse_title_set_attributes(r, 0xD0)?,
        menu_cell_addresses: parse_cell_address_table(r, 0xD8)?,
        menu_vobu_addresses: parse_vobu_address_map(r, 0xDC)?,
        menu_streams: parse_menu_streams(r, 0x100)?,
    })
}

fn parse_header(r: &ByteReader<'_>) -> Result<VmgHeader> {
    let last_sector_of_vmg = r.at(0x0C)?.u32()?;
    let last_sector_of_ifo = r.at(0x1C)?.u32()?;
    let mut c = r.at(0x20)?;
    let version = c.u16()?;
    let category = c.u32()?;
    let mut c = r.at(0x26)?;
    let volume_count = c.u16()?;
    let volume_number = c.u16()?;
    let side_id = c.u8()?;
    let title_set_count = r.at(0x3E)?.u16()?;
    let provider_id = r.at(0x40)?.bytes(32)?;
    let provider_id = String::from_utf8_lossy(provider_id)
        .trim_end_matches(['\0', ' '])
        .to_owned();
    Ok(VmgHeader {
        last_sector_of_vmg,
        last_sector_of_ifo,
        version,
        category,
        volume_count,
        volume_number,
        side_id,
        title_set_count,
        provider_id,
        pos_code: r.at(0x60)?.u64()?,
        header_end_byte: r.at(0x80)?.u32()?,
        menu_vob_start_sector: r.at(0xC0)?.u32()?,
    })
}

/// TT_SRPT: header then 12-byte title entries.
fn parse_title_table(r: &ByteReader<'_>, start: usize) -> Result<Vec<TitleInfo>> {
    let header = read_table_header(r, start)?;
    let count = usize::from(header.count);
    let mut c = r.at(start + 8)?;
    c.ensure_table_fits(count, TITLE_ENTRY_SIZE, header.end)?;
    (0..count)
        .map(|_| {
            let playback_type = c.u8()?;
            Ok(TitleInfo {
                playback_type,
                multi_or_random_pgc: playback_type & 0x40 != 0,
                angle_count: c.u8()?,
                chapter_count: c.u16()?,
                parental_mask: c.u16()?,
                title_set: c.u8()?,
                vts_title_number: c.u8()?,
                title_set_start_sector: c.u32()?,
            })
        })
        .collect()
}

/// VTS_ATRT: header, then one 32-bit offset per title set to its VTS_ATR.
fn parse_title_set_attributes(r: &ByteReader<'_>, field: usize) -> Result<Vec<TitleSetAttributes>> {
    let Some(start) = table_start(r, field)? else {
        return Ok(Vec::new());
    };
    let header = read_table_header(r, start)?;
    let count = usize::from(header.count);
    let mut c = r.at(start + 8)?;
    c.ensure_table_fits(count, 4, header.end)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let offset = c.u32()? as usize;
        let record = start.saturating_add(offset);
        if offset < 8 || record >= header.end {
            return Err(c.invalid(format!("VTS_ATR offset {offset:#x} outside VTS_ATRT")));
        }
        let mut a = r.at(record)?;
        table_end(r, record, a.u32()?)?;
        let category = a.u32()?;
        let base = record + VTS_ATR_ATTRIBUTE_BASE;
        out.push(TitleSetAttributes {
            category,
            menu_streams: parse_menu_streams(r, base)?,
            title_streams: parse_title_streams(r, base + TITLE_PART_OFFSET)?,
        });
    }
    Ok(out)
}
