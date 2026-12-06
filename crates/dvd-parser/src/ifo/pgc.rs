//! Program chain (PGC) parsing.
//!
//! Header layout (offsets from the PGC start): program count 0x02, cell count
//! 0x03, playback time 0x04, prohibited user operations 0x08, audio stream
//! control 0x0C (8 x 2), subpicture stream control 0x1C (32 x 4), next / prev
//! / goup PGC numbers 0x9C, still time 0xA2, playback mode 0xA3, palette 0xA4
//! (16 x 4), then 16-bit offsets of the command table 0xE4, program map 0xE6,
//! cell playback table 0xE8 and cell position table 0xEA.

use super::bcd_time::BcdTime;
use super::byte_reader::ByteReader;
use crate::error::Result;
use crate::model::{
    AudioStreamControl, BlockMode, BlockType, CellPlayback, CellPosition, Command, CommandTable,
    PaletteEntry, Pgc, PlaybackMode, SubpictureStreamControl,
};

const CELL_PLAYBACK_SIZE: usize = 24;
const CELL_POSITION_SIZE: usize = 4;
const COMMAND_SIZE: usize = 8;

/// Parses the PGC that starts at absolute offset `start`.
pub fn parse_pgc(r: &ByteReader<'_>, start: usize) -> Result<Pgc> {
    let mut c = r.at(start)?;
    c.skip(2)?;
    let program_count = c.u8()?;
    let cell_count = c.u8()?;
    let playback_time = BcdTime::from_bytes(c.array()?);
    let prohibited_user_ops = c.u32()?;
    let audio_control = (0..8)
        .map(|_| {
            let v = c.u16()?;
            Ok(AudioStreamControl {
                available: v & 0x8000 != 0,
                stream_number: ((v >> 8) & 0x07) as u8,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let subpicture_control = (0..32)
        .map(|_| {
            let b: [u8; 4] = c.array()?;
            Ok(SubpictureStreamControl {
                available: b[0] & 0x80 != 0,
                four_by_three: b[0] & 0x1f,
                wide: b[1] & 0x1f,
                letterbox: b[2] & 0x1f,
                pan_scan: b[3] & 0x1f,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let next_pgc = c.u16()?;
    let prev_pgc = c.u16()?;
    let goup_pgc = c.u16()?;
    let still_time = c.u8()?;
    let playback_mode = decode_playback_mode(c.u8()?);
    let palette = (0..16)
        .map(|_| {
            let b: [u8; 4] = c.array()?;
            Ok(PaletteEntry {
                y: b[1],
                cr: b[2],
                cb: b[3],
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let command_offset = usize::from(c.u16()?);
    let program_map_offset = usize::from(c.u16()?);
    let cell_playback_offset = usize::from(c.u16()?);
    let cell_position_offset = usize::from(c.u16()?);

    let commands = match command_offset {
        0 => CommandTable::default(),
        off => parse_command_table(r, start + off)?,
    };
    let program_map = read_sub_table(
        r,
        start,
        program_map_offset,
        usize::from(program_count),
        1,
        "program map",
    )?
    .bytes(usize::from(program_count))?
    .to_vec();
    let mut cp = read_sub_table(
        r,
        start,
        cell_playback_offset,
        usize::from(cell_count),
        CELL_PLAYBACK_SIZE,
        "cell playback table",
    )?;
    let cells = (0..cell_count)
        .map(|_| parse_cell_playback(&mut cp))
        .collect::<Result<Vec<_>>>()?;
    let mut pos = read_sub_table(
        r,
        start,
        cell_position_offset,
        usize::from(cell_count),
        CELL_POSITION_SIZE,
        "cell position table",
    )?;
    let cell_positions = (0..cell_count)
        .map(|_| {
            let vob_id = pos.u16()?;
            pos.skip(1)?;
            Ok(CellPosition {
                vob_id,
                cell_id: pos.u8()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(Pgc {
        program_count,
        cell_count,
        playback_time,
        prohibited_user_ops,
        audio_control,
        subpicture_control,
        next_pgc,
        prev_pgc,
        goup_pgc,
        still_time,
        playback_mode,
        palette,
        commands,
        program_map,
        cells,
        cell_positions,
    })
}

/// Positions a reader on a PGC sub-table of `count` entries. A table with
/// entries but a zero offset is a structural error.
fn read_sub_table<'a>(
    r: &ByteReader<'a>,
    pgc_start: usize,
    offset: usize,
    count: usize,
    entry_size: usize,
    what: &str,
) -> Result<ByteReader<'a>> {
    if count > 0 && offset == 0 {
        return Err(r
            .at(pgc_start)?
            .invalid(format!("PGC has {count} entries but no {what}")));
    }
    let c = r.at(pgc_start + offset)?;
    c.ensure_table_fits(count, entry_size, r.len())?;
    Ok(c)
}

/// Command table: counts of pre, post and cell commands, last byte, then commands.
fn parse_command_table(r: &ByteReader<'_>, start: usize) -> Result<CommandTable> {
    let mut c = r.at(start)?;
    let pre = usize::from(c.u16()?);
    let post = usize::from(c.u16()?);
    let cell = usize::from(c.u16()?);
    c.skip(2)?;
    c.ensure_table_fits(pre + post + cell, COMMAND_SIZE, r.len())?;
    let mut take = |n: usize| {
        (0..n)
            .map(|_| c.array().map(Command))
            .collect::<Result<Vec<_>>>()
    };
    Ok(CommandTable {
        pre: take(pre)?,
        post: take(post)?,
        cell: take(cell)?,
    })
}

/// One 24-byte cell playback entry.
fn parse_cell_playback(c: &mut ByteReader<'_>) -> Result<CellPlayback> {
    let flags = c.u8()?;
    let flags2 = c.u8()?;
    Ok(CellPlayback {
        block_mode: match flags >> 6 {
            0 => BlockMode::NotInBlock,
            1 => BlockMode::First,
            2 => BlockMode::InBlock,
            _ => BlockMode::Last,
        },
        block_type: match (flags >> 4) & 0x03 {
            0 => BlockType::None,
            1 => BlockType::Angle,
            other => BlockType::Reserved(other),
        },
        seamless_play: flags & 0x08 != 0,
        interleaved: flags & 0x04 != 0,
        stc_discontinuity: flags & 0x02 != 0,
        seamless_angle: flags & 0x01 != 0,
        vobu_still: flags2 & 0x40 != 0,
        restricted: flags2 & 0x20 != 0,
        cell_type: flags2 & 0x1f,
        still_time: c.u8()?,
        command_number: c.u8()?,
        playback_time: BcdTime::from_bytes(c.array()?),
        first_sector: c.u32()?,
        first_ilvu_end_sector: c.u32()?,
        last_vobu_start_sector: c.u32()?,
        last_sector: c.u32()?,
    })
}

/// 0 is sequential; otherwise bit 7 picks shuffle over random and the low
/// seven bits hold the program count minus one.
fn decode_playback_mode(byte: u8) -> PlaybackMode {
    let program_count = (byte & 0x7f) + 1;
    match byte {
        0 => PlaybackMode::Sequential,
        b if b & 0x80 != 0 => PlaybackMode::Shuffle { program_count },
        _ => PlaybackMode::Random { program_count },
    }
}
