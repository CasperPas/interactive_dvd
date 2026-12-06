//! Title set information (`VTS_nn_0.IFO`).
//!
//! VTSI_MAT fields used here: identifier 0x00, last sectors 0x0C / 0x1C,
//! version 0x20, category 0x22, header end 0x80, menu VOB start 0xC0, title
//! VOB start 0xC4, then sector pointers to PTT_SRPT 0xC8, VTS_PGCIT 0xCC,
//! VTSM PGCI_UT 0xD0, VTS_TMAPT 0xD4, VTSM C_ADT 0xD8, VTSM VOBU_ADMAP 0xDC,
//! VTS C_ADT 0xE0 and VTS VOBU_ADMAP 0xE4; menu stream attributes at 0x100
//! and title stream attributes at 0x200.

use super::byte_reader::ByteReader;
use super::cell_address_table::{parse_cell_address_table, parse_vobu_address_map};
use super::pgc_table::{PgcDomain, parse_pgci_ut, parse_pgcit, pgc_budget};
use super::stream_attributes::{parse_menu_streams, parse_title_streams};
use super::table_header::{TableHeader, read_table_header, table_start};
use crate::error::Result;
use crate::model::{PartOfTitle, TimeMap, TimeMapEntry, TitleSet, VtsHeader};

/// Identifier at the start of every `VTS_nn_0.IFO`.
pub const VTS_IDENTIFIER: &[u8; 12] = b"DVDVIDEO-VTS";
const PART_OF_TITLE_SIZE: usize = 4;

/// Parses a whole `VTS_nn_0.IFO` (or `.BUP`) for title set `number`.
pub fn parse_vts(r: &ByteReader<'_>, number: u8) -> Result<TitleSet> {
    if r.at(0)?.bytes(12)? != VTS_IDENTIFIER {
        return Err(r.invalid("missing DVDVIDEO-VTS identifier"));
    }
    let mut c = r.at(0x20)?;
    let version = c.u16()?;
    let category = c.u32()?;
    let header = VtsHeader {
        last_sector_of_vts: r.at(0x0C)?.u32()?,
        last_sector_of_ifo: r.at(0x1C)?.u32()?,
        version,
        category,
        header_end_byte: r.at(0x80)?.u32()?,
        menu_vob_start_sector: r.at(0xC0)?.u32()?,
        title_vob_start_sector: r.at(0xC4)?.u32()?,
    };
    let title_pgcs = match table_start(r, 0xCC)? {
        Some(start) => parse_pgcit(r, start, PgcDomain::Title, &mut pgc_budget(r))?,
        None => {
            return Err(r
                .at(0xCC)?
                .invalid("title set has no PGC information table"));
        }
    };
    Ok(TitleSet {
        number,
        header,
        parts_of_title: parse_parts_of_title(r, 0xC8)?,
        title_pgcs,
        menus: parse_pgci_ut(r, 0xD0)?,
        time_maps: parse_time_maps(r, 0xD4)?,
        menu_cell_addresses: parse_cell_address_table(r, 0xD8)?,
        menu_vobu_addresses: parse_vobu_address_map(r, 0xDC)?,
        title_cell_addresses: parse_cell_address_table(r, 0xE0)?,
        title_vobu_addresses: parse_vobu_address_map(r, 0xE4)?,
        menu_streams: parse_menu_streams(r, 0x100)?,
        title_streams: parse_title_streams(r, 0x200)?,
    })
}

/// Reads the per-entry 32-bit offsets that follow a table header and checks
/// each lands inside the table, after the offset list itself.
fn read_offsets(r: &ByteReader<'_>, header: &TableHeader) -> Result<Vec<usize>> {
    let count = usize::from(header.count);
    let mut c = r.at(header.start + 8)?;
    c.ensure_table_fits(count, 4, header.end)?;
    let first_allowed = header.start + 8 + count * 4;
    (0..count)
        .map(|_| {
            let offset = c.u32()? as usize;
            let abs = header.start.saturating_add(offset);
            if abs < first_allowed || abs > header.end {
                return Err(c.invalid(format!("entry offset {offset:#x} outside its table")));
            }
            Ok(abs)
        })
        .collect()
}

/// PTT_SRPT: per title, a list of (PGC number, program number) pairs. A
/// title's list runs up to the next title's offset or the table end.
fn parse_parts_of_title(r: &ByteReader<'_>, field: usize) -> Result<Vec<Vec<PartOfTitle>>> {
    let Some(start) = table_start(r, field)? else {
        return Ok(Vec::new());
    };
    let header = read_table_header(r, start)?;
    let offsets = read_offsets(r, &header)?;
    let mut titles = Vec::with_capacity(offsets.len());
    for (i, &from) in offsets.iter().enumerate() {
        let to = offsets.get(i + 1).copied().unwrap_or(header.end);
        if to < from {
            return Err(r.at(from)?.invalid("PTT lists are out of order"));
        }
        let count = (to - from) / PART_OF_TITLE_SIZE;
        let mut c = r.at(from)?;
        let parts = (0..count)
            .map(|_| {
                Ok(PartOfTitle {
                    pgc_number: c.u16()?,
                    program_number: c.u16()?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        titles.push(parts);
    }
    Ok(titles)
}

/// VTS_TMAPT: per title PGC, a time unit and a list of VOBU sectors.
fn parse_time_maps(r: &ByteReader<'_>, field: usize) -> Result<Vec<TimeMap>> {
    let Some(start) = table_start(r, field)? else {
        return Ok(Vec::new());
    };
    let header = read_table_header(r, start)?;
    let mut maps = Vec::with_capacity(usize::from(header.count));
    for map_start in read_offsets(r, &header)? {
        let mut c = r.at(map_start)?;
        let time_unit_seconds = c.u8()?;
        c.skip(1)?;
        let count = usize::from(c.u16()?);
        c.ensure_table_fits(count, 4, header.end)?;
        let entries = (0..count)
            .map(|_| {
                let v = c.u32()?;
                Ok(TimeMapEntry {
                    sector: v & 0x7fff_ffff,
                    discontinuity: v & 0x8000_0000 != 0,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        maps.push(TimeMap {
            time_unit_seconds,
            entries,
        });
    }
    Ok(maps)
}
