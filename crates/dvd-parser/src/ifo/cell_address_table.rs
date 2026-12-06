//! Cell address table (C_ADT) and VOBU address map (VOBU_ADMAP).
//!
//! C_ADT: 8-byte header (VOB ID count, reserved, last byte) followed by
//! 12-byte entries `VOB ID (2), Cell ID (1), reserved (1), first sector (4),
//! last sector (4)`. The entry count comes from the table length, not from
//! the header count, which counts VOBs.
//!
//! VOBU_ADMAP: a 4-byte last-byte field followed by 4-byte VOBU start sectors.

use super::byte_reader::ByteReader;
use super::table_header::{read_table_header, table_end, table_start};
use crate::error::Result;
use crate::model::CellAddress;

const CELL_ADDRESS_ENTRY_SIZE: usize = 12;

/// Parses the C_ADT whose sector pointer sits at `field`; empty when absent.
pub fn parse_cell_address_table(r: &ByteReader<'_>, field: usize) -> Result<Vec<CellAddress>> {
    let Some(start) = table_start(r, field)? else {
        return Ok(Vec::new());
    };
    let header = read_table_header(r, start)?;
    let count = (header.end - start - 8) / CELL_ADDRESS_ENTRY_SIZE;
    let mut c = r.at(start + 8)?;
    c.ensure_table_fits(count, CELL_ADDRESS_ENTRY_SIZE, header.end)?;
    let mut cells = Vec::with_capacity(count);
    for _ in 0..count {
        let vob_id = c.u16()?;
        let cell_id = c.u8()?;
        c.skip(1)?;
        let first_sector = c.u32()?;
        let last_sector = c.u32()?;
        if last_sector < first_sector {
            return Err(c.invalid(format!(
                "cell address v{vob_id}c{cell_id}: last sector {last_sector} before first {first_sector}"
            )));
        }
        cells.push(CellAddress {
            vob_id,
            cell_id,
            first_sector,
            last_sector,
        });
    }
    Ok(cells)
}

/// Parses the VOBU_ADMAP whose sector pointer sits at `field`; empty when absent.
pub fn parse_vobu_address_map(r: &ByteReader<'_>, field: usize) -> Result<Vec<u32>> {
    let Some(start) = table_start(r, field)? else {
        return Ok(Vec::new());
    };
    let mut c = r.at(start)?;
    let last_byte = c.u32()?;
    let end = table_end(r, start, last_byte)?;
    let count = end.saturating_sub(start + 4) / 4;
    c.ensure_table_fits(count, 4, end)?;
    (0..count).map(|_| c.u32()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with a pointer to sector 1 at offset 0 and a table at 2048.
    fn file_with_table(table: &[u8]) -> Vec<u8> {
        let mut data = vec![0u8; 2048];
        data[0..4].copy_from_slice(&1u32.to_be_bytes());
        data.extend_from_slice(table);
        data
    }

    #[test]
    fn parses_cell_addresses() {
        let mut t = vec![0, 1, 0, 0, 0, 0, 0, 31];
        t.extend([0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 9]);
        t.extend([0, 1, 2, 0, 0, 0, 0, 10, 0, 0, 0, 19]);
        let data = file_with_table(&t);
        let cells = parse_cell_address_table(&ByteReader::new("T", &data), 0).unwrap();
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[1].cell_id, 2);
        assert_eq!((cells[1].first_sector, cells[1].last_sector), (10, 19));
    }

    #[test]
    fn reversed_cell_range_is_invalid() {
        let mut t = vec![0, 1, 0, 0, 0, 0, 0, 19];
        t.extend([0, 1, 1, 0, 0, 0, 0, 9, 0, 0, 0, 1]);
        let data = file_with_table(&t);
        assert!(parse_cell_address_table(&ByteReader::new("T", &data), 0).is_err());
    }

    #[test]
    fn parses_vobu_map() {
        let t = [0, 0, 0, 11, 0, 0, 0, 0, 0, 0, 0, 7];
        let data = file_with_table(&t);
        let map = parse_vobu_address_map(&ByteReader::new("T", &data), 0).unwrap();
        assert_eq!(map, vec![0, 7]);
    }
}
