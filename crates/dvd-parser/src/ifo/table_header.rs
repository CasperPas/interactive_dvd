//! Shared helpers for locating IFO tables and validating their headers.
//!
//! Most IFO tables begin with an 8-byte header: a 16-bit entry count, two
//! reserved bytes, and the 32-bit offset of the table's last byte relative to
//! its start. These helpers check that the table lies inside the file.

use super::byte_reader::{ByteReader, SECTOR_SIZE};
use crate::error::{ParseError, Result};

/// The header of a table and its absolute extent in the file.
#[derive(Debug, Clone, Copy)]
pub struct TableHeader {
    /// Absolute offset of the table start.
    pub start: usize,
    /// The 16-bit count field (its meaning depends on the table).
    pub count: u16,
    /// Absolute end of the table, exclusive.
    pub end: usize,
}

/// Reads the sector pointer at `field` and turns it into a byte offset.
/// A zero pointer means the table is absent. A pointer at or past the end
/// of the file is a structural error.
pub fn table_start(r: &ByteReader<'_>, field: usize) -> Result<Option<usize>> {
    let mut c = r.at(field)?;
    let sector = c.u32()?;
    if sector == 0 {
        return Ok(None);
    }
    let start = (sector as usize).saturating_mul(SECTOR_SIZE);
    if start >= r.len() {
        return Err(r.at(field)?.invalid(format!(
            "table pointer to sector {sector} lies past the end of the file"
        )));
    }
    Ok(Some(start))
}

/// Reads the standard 8-byte table header at absolute `start`.
pub fn read_table_header(r: &ByteReader<'_>, start: usize) -> Result<TableHeader> {
    let mut c = r.at(start)?;
    let count = c.u16()?;
    c.skip(2)?;
    let last_byte = c.u32()?;
    let end = table_end(r, start, last_byte)?;
    if end - start < 8 {
        return Err(r.at(start)?.invalid(format!(
            "table end address {last_byte:#x} is inside the table header"
        )));
    }
    Ok(TableHeader { start, count, end })
}

/// Turns a "last byte" field into an absolute exclusive end, checking that it
/// stays inside the file.
pub fn table_end(r: &ByteReader<'_>, start: usize, last_byte: u32) -> Result<usize> {
    let end = start
        .checked_add(last_byte as usize)
        .and_then(|e| e.checked_add(1))
        .filter(|e| *e <= r.len())
        .ok_or_else(|| {
            ParseError::invalid(
                r.file(),
                start as u64,
                format!("table end address {last_byte:#x} lies past the end of the file"),
            )
        })?;
    Ok(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_pointer_means_absent() {
        let data = [0u8; 16];
        assert!(
            table_start(&ByteReader::new("T", &data), 0)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn pointer_past_end_is_invalid() {
        let data = [0, 0, 0, 9, 0, 0, 0, 0];
        assert!(table_start(&ByteReader::new("T", &data), 0).is_err());
    }

    #[test]
    fn end_address_must_stay_inside_file() {
        let mut data = vec![0u8; 32];
        data[0..2].copy_from_slice(&3u16.to_be_bytes());
        data[4..8].copy_from_slice(&31u32.to_be_bytes());
        let h = read_table_header(&ByteReader::new("T", &data), 0).unwrap();
        assert_eq!((h.count, h.end), (3, 32));
        data[4..8].copy_from_slice(&32u32.to_be_bytes());
        assert!(read_table_header(&ByteReader::new("T", &data), 0).is_err());
    }
}
