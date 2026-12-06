//! Conversion of one parsed PGC into its manifest form.

use dvd_parser::model as parsed;

use super::pgc::{BlockMode, BlockType, Cell, Pgc, PgcEntry, PlaybackMode, SubpictureMapping};
use super::timeline::timeline_key;
use crate::vm::VmCommand;

/// Where a PGC lives: its domain, the domain its cells' timeline units
/// belong to, and how to name another PGC of the same table.
pub(super) struct PgcPlace<'a> {
    pub domain: &'a str,
    pub cell_domain: &'a str,
    pub key_of: &'a dyn Fn(u16) -> String,
}

/// Converts `entry`'s PGC (numbered `number` in its table).
pub(super) fn convert_entry(entry: &parsed::PgcEntry, number: u16, place: &PgcPlace<'_>) -> Pgc {
    let kind = match entry.kind {
        parsed::PgcKind::Title {
            entry: true,
            vts_title_number,
        } => Some(PgcEntry::Title(vts_title_number)),
        parsed::PgcKind::Menu { entry: true, menu } => Some(PgcEntry::Menu(menu_id(menu))),
        _ => None,
    };
    let mut pgc = convert_pgc(&entry.pgc, number, place);
    pgc.entry = kind;
    pgc.parental_mask = entry.parental_mask;
    pgc
}

/// Menu id as coded in JumpSS / CallSS instructions.
fn menu_id(menu: parsed::MenuType) -> u8 {
    match menu {
        parsed::MenuType::Title => 2,
        parsed::MenuType::Root => 3,
        parsed::MenuType::Subpicture => 4,
        parsed::MenuType::Audio => 5,
        parsed::MenuType::Angle => 6,
        parsed::MenuType::Chapter => 7,
        parsed::MenuType::Other(id) => id,
    }
}

/// Converts a PGC without search-pointer information (first play).
pub(super) fn convert_pgc(p: &parsed::Pgc, number: u16, place: &PgcPlace<'_>) -> Pgc {
    let link = |n: u16| (n != 0).then(|| (place.key_of)(n));
    let commands = |list: &[parsed::Command]| list.iter().map(|c| VmCommand::new(c.0)).collect();
    Pgc {
        number,
        domain: place.domain.to_owned(),
        entry: None,
        parental_mask: 0,
        playback_mode: match p.playback_mode {
            parsed::PlaybackMode::Sequential => PlaybackMode::Sequential,
            parsed::PlaybackMode::Random { program_count } => PlaybackMode::Random(program_count),
            parsed::PlaybackMode::Shuffle { program_count } => PlaybackMode::Shuffle(program_count),
        },
        next: link(p.next_pgc),
        prev: link(p.prev_pgc),
        goup: link(p.goup_pgc),
        still_time: p.still_time,
        uops: p.prohibited_user_ops,
        audio_map: (0u8..)
            .zip(&p.audio_control)
            .filter(|(_, a)| a.available)
            .map(|(i, a)| (i, a.stream_number))
            .collect(),
        subpicture_map: (0u8..)
            .zip(&p.subpicture_control)
            .filter(|(_, s)| s.available)
            .map(|(i, s)| {
                let mapping = SubpictureMapping {
                    four_by_three: s.four_by_three,
                    wide: s.wide,
                    letterbox: s.letterbox,
                    panscan: s.pan_scan,
                };
                (i, mapping)
            })
            .collect(),
        palette: p
            .palette
            .iter()
            .map(|c| format!("{:02x}{:02x}{:02x}", c.y, c.cr, c.cb))
            .collect(),
        programs: p.program_map.clone(),
        pre: commands(&p.commands.pre),
        post: commands(&p.commands.post),
        cell_cmds: commands(&p.commands.cell),
        cells: p
            .cells
            .iter()
            .zip(&p.cell_positions)
            .map(|(c, pos)| convert_cell(c, pos, place.cell_domain))
            .collect(),
    }
}

fn convert_cell(c: &parsed::CellPlayback, pos: &parsed::CellPosition, domain: &str) -> Cell {
    Cell {
        cell_ref: timeline_key(domain, pos.vob_id, pos.cell_id),
        still_time: c.still_time,
        cmd: c.command_number,
        block_mode: match c.block_mode {
            parsed::BlockMode::NotInBlock => BlockMode::Normal,
            parsed::BlockMode::First => BlockMode::First,
            parsed::BlockMode::InBlock => BlockMode::InBlock,
            parsed::BlockMode::Last => BlockMode::Last,
        },
        block_type: match c.block_type {
            parsed::BlockType::None => BlockType::None,
            parsed::BlockType::Angle => BlockType::Angle,
            parsed::BlockType::Reserved(_) => BlockType::Reserved,
        },
    }
}
