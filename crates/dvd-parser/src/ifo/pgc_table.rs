//! PGC information tables: PGCIT (title PGCs) and PGCI_UT (menu PGCs by
//! language unit, each unit being its own PGCIT).
//!
//! PGCIT: 8-byte header (search pointer count, reserved, last byte) then
//! 8-byte search pointers `entry id (1), block flags (1), parental mask (2),
//! PGC offset (4)`, offsets relative to the PGCIT start.
//! PGCI_UT: 8-byte header (language unit count, reserved, last byte) then
//! 8-byte units `language (2), extension (1), menu existence (1), PGCIT
//! offset (4)`, offsets relative to the PGCI_UT start.

use std::collections::HashMap;

use super::byte_reader::ByteReader;
use super::pgc::parse_pgc;
use super::stream_attributes::raw_code;
use super::table_header::{read_table_header, table_start};
use crate::error::Result;
use crate::model::{MenuLanguageUnit, MenuPgcTable, MenuType, Pgc, PgcEntry, PgcKind};

const SEARCH_POINTER_SIZE: usize = 8;
const LANGUAGE_UNIT_SIZE: usize = 8;

/// Whether a PGCIT belongs to a title domain or a menu domain; this decides
/// how the entry byte of each search pointer is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PgcDomain {
    Title,
    Menu,
}

/// Size budget for the PGCs produced from one table, in "items" (commands,
/// cells, program map entries). Shared PGCs are copied into every search
/// pointer that names them, so a crafted table could multiply a large PGC
/// many times over; the budget is the IFO size, far above any real disc.
pub fn pgc_budget(r: &ByteReader<'_>) -> usize {
    r.len()
}

/// Parses a PGCIT starting at absolute `start`, charging each PGC copy to `budget`.
pub fn parse_pgcit(
    r: &ByteReader<'_>,
    start: usize,
    domain: PgcDomain,
    budget: &mut usize,
) -> Result<Vec<PgcEntry>> {
    let header = read_table_header(r, start)?;
    let count = usize::from(header.count);
    let mut c = r.at(start + 8)?;
    c.ensure_table_fits(count, SEARCH_POINTER_SIZE, header.end)?;
    // Several search pointers may share one PGC; parse each offset once.
    let mut parsed: HashMap<u32, Pgc> = HashMap::new();
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let entry_id = c.u8()?;
        c.skip(1)?;
        let parental_mask = c.u16()?;
        let table_offset = c.u32()?;
        let pgc_start = start.saturating_add(table_offset as usize);
        if table_offset < 8 || pgc_start >= header.end {
            return Err(c.invalid(format!("PGC offset {table_offset:#x} outside its PGCIT")));
        }
        let pgc = match parsed.get(&table_offset) {
            Some(pgc) => pgc.clone(),
            None => {
                let pgc = parse_pgc(r, pgc_start)?;
                parsed.insert(table_offset, pgc.clone());
                pgc
            }
        };
        let weight = 1
            + pgc.commands.pre.len()
            + pgc.commands.post.len()
            + pgc.commands.cell.len()
            + pgc.cells.len()
            + pgc.program_map.len();
        *budget = budget.checked_sub(weight).ok_or_else(|| {
            c.invalid("shared PGC references exceed the size budget of this file")
        })?;
        let entry = entry_id & 0x80 != 0;
        let kind = match domain {
            PgcDomain::Title => PgcKind::Title {
                entry,
                vts_title_number: entry_id & 0x7f,
            },
            PgcDomain::Menu => PgcKind::Menu {
                entry,
                menu: MenuType::from_id(entry_id & 0x0f),
            },
        };
        entries.push(PgcEntry {
            entry_id,
            kind,
            parental_mask,
            table_offset,
            pgc,
        });
    }
    Ok(entries)
}

/// Parses the PGCI_UT whose sector pointer sits at `field`; `None` when absent.
pub fn parse_pgci_ut(r: &ByteReader<'_>, field: usize) -> Result<Option<MenuPgcTable>> {
    let Some(start) = table_start(r, field)? else {
        return Ok(None);
    };
    let header = read_table_header(r, start)?;
    let count = usize::from(header.count);
    let mut c = r.at(start + 8)?;
    c.ensure_table_fits(count, LANGUAGE_UNIT_SIZE, header.end)?;
    let mut language_units = Vec::with_capacity(count);
    let mut budget = pgc_budget(r);
    for _ in 0..count {
        let language = raw_code(c.array()?);
        let language_extension = c.u8()?;
        let menu_existence = c.u8()?;
        let offset = c.u32()?;
        let unit_start = start.saturating_add(offset as usize);
        if offset < 8 || unit_start >= header.end {
            return Err(c.invalid(format!(
                "language unit offset {offset:#x} outside its PGCI_UT"
            )));
        }
        let pgcs = parse_pgcit(r, unit_start, PgcDomain::Menu, &mut budget)?;
        language_units.push(MenuLanguageUnit {
            language,
            language_extension,
            menu_existence,
            pgcs,
        });
    }
    Ok(Some(MenuPgcTable { language_units }))
}
