//! IFO parsing: turns the `VIDEO_TS.IFO` and `VTS_nn_0.IFO` files of a
//! source into a [`Disc`].
//!
//! Each IFO is parsed in full and validated structurally (identifier string,
//! table pointers and table end addresses inside the file, entry counts that
//! fit their tables). When an `.IFO` is missing or fails, its `.BUP` copy is
//! parsed instead and a warning is recorded on the disc.

pub mod bcd_time;
pub mod byte_reader;
mod cell_address_table;
mod parental_management;
mod pgc;
mod pgc_table;
mod stream_attributes;
mod table_header;
mod vmgi;
mod vtsi;

use byte_reader::ByteReader;

use crate::error::{ParseError, Result};
use crate::model::Disc;
use crate::source::DvdSource;

/// Most title sets a disc can have (`VTS_01` .. `VTS_99`).
const MAX_TITLE_SETS: u16 = 99;

/// Parses the video manager and every title set of `source`.
pub fn parse_disc(source: &dyn DvdSource) -> Result<Disc> {
    let mut warnings = Vec::new();
    let vmg = load_with_backup(source, "VIDEO_TS", &mut warnings, vmgi::parse_vmg)?;
    let count = vmg.header.title_set_count;
    if count > MAX_TITLE_SETS {
        return Err(ParseError::invalid(
            "VIDEO_TS.IFO",
            0x3E,
            format!("{count} title sets (max {MAX_TITLE_SETS})"),
        ));
    }
    let mut title_sets = Vec::with_capacity(usize::from(count));
    for number in 1..=count as u8 {
        let stem = format!("VTS_{number:02}_0");
        title_sets.push(load_with_backup(source, &stem, &mut warnings, |r| {
            vtsi::parse_vts(r, number)
        })?);
    }
    Ok(Disc {
        vmg,
        title_sets,
        warnings,
    })
}

/// Parses `<stem>.IFO`; if that file is missing or fails to parse, parses
/// `<stem>.BUP` instead and records why in `warnings`.
fn load_with_backup<T>(
    source: &dyn DvdSource,
    stem: &str,
    warnings: &mut Vec<String>,
    parse: impl Fn(&ByteReader<'_>) -> Result<T>,
) -> Result<T> {
    let parse_file = |name: &str| -> Result<T> {
        let data = source.read_file(name)?;
        parse(&ByteReader::new(name, &data))
    };
    let ifo = format!("{stem}.IFO");
    match parse_file(&ifo) {
        Ok(parsed) => Ok(parsed),
        Err(primary) => {
            let bup = format!("{stem}.BUP");
            match parse_file(&bup) {
                Ok(parsed) => {
                    warnings.push(format!("{ifo} unusable ({primary}); parsed {bup} instead"));
                    Ok(parsed)
                }
                Err(backup_error) => Err(ParseError::BackupAlsoFailed {
                    file: ifo,
                    primary: Box::new(primary),
                    backup_error: Box::new(backup_error),
                }),
            }
        }
    }
}
