//! Parental management information table (PTL_MAIT) of the video manager.
//!
//! Header: country count (2), title set count (2), last byte (4). Then one
//! 8-byte record per country: country code (2), reserved (2), offset of its
//! mask table relative to PTL_MAIT (2), reserved (2). Each mask table holds 8
//! levels, level 8 first, each with `title set count + 1` 16-bit masks.

use super::byte_reader::ByteReader;
use super::stream_attributes::raw_code;
use super::table_header::{read_table_header, table_start};
use crate::error::Result;
use crate::model::{ParentalCountry, ParentalManagement};

const COUNTRY_RECORD_SIZE: usize = 8;
const PARENTAL_LEVELS: usize = 8;

/// Parses the PTL_MAIT whose sector pointer sits at `field`; `None` when absent.
pub fn parse_parental_management(
    r: &ByteReader<'_>,
    field: usize,
) -> Result<Option<ParentalManagement>> {
    let Some(start) = table_start(r, field)? else {
        return Ok(None);
    };
    let header = read_table_header(r, start)?;
    let country_count = usize::from(header.count);
    let title_set_count = r.at(start + 2)?.u16()?;
    let masks_per_level = usize::from(title_set_count) + 1;
    let mut c = r.at(start + 8)?;
    c.ensure_table_fits(country_count, COUNTRY_RECORD_SIZE, header.end)?;
    let mut countries = Vec::with_capacity(country_count);
    for _ in 0..country_count {
        let country_code = raw_code(c.array()?);
        c.skip(2)?;
        let offset = usize::from(c.u16()?);
        c.skip(2)?;
        let mut m = r.at(start + offset)?;
        m.ensure_table_fits(PARENTAL_LEVELS * masks_per_level, 2, header.end)?;
        let mut levels = (0..PARENTAL_LEVELS)
            .map(|_| {
                (0..masks_per_level)
                    .map(|_| m.u16())
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        // Stored from level 8 down to level 1; keep index = level - 1.
        levels.reverse();
        countries.push(ParentalCountry {
            country_code,
            levels,
        });
    }
    Ok(Some(ParentalManagement {
        title_set_count,
        countries,
    }))
}
