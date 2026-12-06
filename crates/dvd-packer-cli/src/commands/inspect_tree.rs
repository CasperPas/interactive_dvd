//! Human-readable tree view of a parsed disc for `inspect`.

use std::io::{self, Write};

use dvd_parser::Disc;
use dvd_parser::model::{MenuPgcTable, Pgc, PgcEntry, TitleInfo, TitleSet};

use super::inspect_stream_lines::{write_menu_streams, write_title_streams};

/// Writes the whole tree: header, titles, VMG menus, then each title set.
pub fn write_tree(out: &mut impl Write, disc: &Disc) -> io::Result<()> {
    let h = &disc.vmg.header;
    writeln!(
        out,
        "Disc: VMG version {:#06x}, provider \"{}\", {} title set(s), {} title(s)",
        h.version,
        h.provider_id,
        h.title_set_count,
        disc.vmg.titles.len()
    )?;
    for warning in &disc.warnings {
        writeln!(out, "  warning: {warning}")?;
    }
    writeln!(out, "Titles:")?;
    for (i, title) in disc.vmg.titles.iter().enumerate() {
        write_title(out, disc, i + 1, title)?;
    }
    if let Some(fp) = &disc.vmg.first_play_pgc {
        writeln!(out, "First-play PGC:")?;
        write_pgc(out, "  ", fp)?;
    }
    writeln!(out, "VMG menus:")?;
    write_menu_streams(out, "  ", &disc.vmg.menu_streams)?;
    write_menus(out, "  ", disc.vmg.menus.as_ref())?;
    writeln!(
        out,
        "  cell addresses: {}, VOBU map entries: {}",
        disc.vmg.menu_cell_addresses.len(),
        disc.vmg.menu_vobu_addresses.len()
    )?;
    for vts in &disc.title_sets {
        write_title_set(out, vts)?;
    }
    Ok(())
}

/// One disc title with its chapters and the summed time of its PGCs.
fn write_title(out: &mut impl Write, disc: &Disc, ttn: usize, t: &TitleInfo) -> io::Result<()> {
    let parts = disc
        .title_sets
        .get(usize::from(t.title_set).wrapping_sub(1))
        .and_then(|vts| {
            Some((
                vts,
                vts.parts_of_title
                    .get(usize::from(t.vts_title_number).wrapping_sub(1))?,
            ))
        });
    let mut pgcs: Vec<u16> = parts
        .map(|(_, p)| p.iter().map(|c| c.pgc_number).collect())
        .unwrap_or_default();
    pgcs.sort_unstable();
    pgcs.dedup();
    let millis: u64 = parts.map_or(0, |(vts, _)| {
        pgcs.iter()
            .filter_map(|n| vts.title_pgcs.get(usize::from(*n).wrapping_sub(1)))
            .map(|e| e.pgc.playback_time.as_millis())
            .sum()
    });
    writeln!(
        out,
        "  Title {ttn}: VTS {} title {}, {} chapter(s), {} angle(s), duration {}",
        t.title_set,
        t.vts_title_number,
        t.chapter_count,
        t.angle_count,
        format_millis(millis)
    )?;
    for (i, part) in parts
        .map(|(_, p)| p.as_slice())
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        writeln!(
            out,
            "    Chapter {}: PGC {} program {}",
            i + 1,
            part.pgc_number,
            part.program_number
        )?;
    }
    Ok(())
}

fn write_title_set(out: &mut impl Write, vts: &TitleSet) -> io::Result<()> {
    writeln!(out, "Title set {}:", vts.number)?;
    writeln!(out, "  Title streams:")?;
    write_title_streams(out, "    ", &vts.title_streams)?;
    writeln!(out, "  Title PGCs:")?;
    for (i, entry) in vts.title_pgcs.iter().enumerate() {
        write_pgc_entry(out, "    ", i + 1, entry)?;
    }
    writeln!(out, "  Menus:")?;
    write_menu_streams(out, "    ", &vts.menu_streams)?;
    write_menus(out, "    ", vts.menus.as_ref())?;
    writeln!(
        out,
        "  cell addresses: menu {}, title {}; VOBU map entries: menu {}, title {}; time maps: {}",
        vts.menu_cell_addresses.len(),
        vts.title_cell_addresses.len(),
        vts.menu_vobu_addresses.len(),
        vts.title_vobu_addresses.len(),
        vts.time_maps.len()
    )
}

fn write_menus(out: &mut impl Write, indent: &str, menus: Option<&MenuPgcTable>) -> io::Result<()> {
    let Some(menus) = menus else {
        return writeln!(out, "{indent}no menu PGCs");
    };
    for unit in &menus.language_units {
        writeln!(
            out,
            "{indent}Language \"{}\" (menus {:#04x}):",
            unit.language, unit.menu_existence
        )?;
        for (i, entry) in unit.pgcs.iter().enumerate() {
            write_pgc_entry(out, &format!("{indent}  "), i + 1, entry)?;
        }
    }
    Ok(())
}

fn write_pgc_entry(out: &mut impl Write, indent: &str, n: usize, e: &PgcEntry) -> io::Result<()> {
    writeln!(out, "{indent}PGC {n} {:?}:", e.kind)?;
    write_pgc(out, &format!("{indent}  "), &e.pgc)
}

/// A PGC: summary line, commands as hex, then its cells.
fn write_pgc(out: &mut impl Write, indent: &str, p: &Pgc) -> io::Result<()> {
    writeln!(
        out,
        "{indent}{} program(s), {} cell(s), time {}, next {} prev {} goup {}, still {}, {:?}, uops {:#010x}",
        p.program_count,
        p.cell_count,
        p.playback_time,
        p.next_pgc,
        p.prev_pgc,
        p.goup_pgc,
        p.still_time,
        p.playback_mode,
        p.prohibited_user_ops
    )?;
    writeln!(out, "{indent}program map: {:?}", p.program_map)?;
    for (label, cmds) in [
        ("pre", &p.commands.pre),
        ("post", &p.commands.post),
        ("cell", &p.commands.cell),
    ] {
        for (i, cmd) in cmds.iter().enumerate() {
            let decoded = dvd_core::vm::decode(cmd.0);
            writeln!(out, "{indent}{label} {}: {cmd}  {decoded}", i + 1)?;
        }
    }
    for (i, (cell, pos)) in p.cells.iter().zip(&p.cell_positions).enumerate() {
        writeln!(
            out,
            "{indent}cell {}: v{}c{} sectors {}..={} time {} still {} cmd {} {:?}/{:?}",
            i + 1,
            pos.vob_id,
            pos.cell_id,
            cell.first_sector,
            cell.last_sector,
            cell.playback_time,
            cell.still_time,
            cell.command_number,
            cell.block_mode,
            cell.block_type
        )?;
    }
    Ok(())
}

fn format_millis(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}
