//! The Structure tab's tree, from the parsed disc (the data `inspect
//! --json` prints): titles with chapters and angles, the first-play PGC,
//! and per domain its PGCs with their cells. Titles and PGCs carry the
//! structure option that leaves them out; PGCs use the manifest keys.

use dvd_core::manifest::{menu_pgc_key, title_pgc_key};
use dvd_parser::Disc;
use dvd_parser::model::{BlockType, MenuPgcTable, MenuType, Pgc, PgcEntry, PgcKind};

use crate::disc_summary::{format_millis, title_millis};

/// What a row's skip box leaves out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipTarget {
    Title(u8),
    Pgc(String),
}

/// One tree row; `details` are shown when the row is expanded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub label: String,
    pub skip: Option<SkipTarget>,
    pub details: Vec<String>,
}

/// A collapsible group of rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeSection {
    pub label: String,
    pub rows: Vec<TreeRow>,
}

/// The whole tree, in disc order.
pub fn structure_tree(disc: &Disc) -> Vec<TreeSection> {
    let mut sections = vec![titles_section(disc)];
    if let Some(fp) = &disc.vmg.first_play_pgc {
        sections.push(TreeSection {
            label: "First play".to_owned(),
            rows: vec![TreeRow {
                label: format!(
                    "fp: {} pre-command(s), {} cell(s)",
                    fp.commands.pre.len(),
                    fp.cells.len()
                ),
                skip: None,
                details: cell_lines(fp),
            }],
        });
    }
    sections.push(menu_section("VMG menus", "vmgm", disc.vmg.menus.as_ref()));
    for vts in &disc.title_sets {
        let n = vts.number;
        sections.push(menu_section(
            &format!("VTS {n} menus"),
            &format!("vts{n}m"),
            vts.menus.as_ref(),
        ));
        let rows = (1..)
            .zip(&vts.title_pgcs)
            .map(|(pgcn, e)| pgc_row(title_pgc_key(n, pgcn), e))
            .collect();
        sections.push(TreeSection {
            label: format!("VTS {n} title PGCs"),
            rows,
        });
    }
    sections
}

fn titles_section(disc: &Disc) -> TreeSection {
    let rows = disc
        .vmg
        .titles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let ttn = (i + 1) as u8;
            let parts = disc
                .title_sets
                .get(usize::from(t.title_set).wrapping_sub(1))
                .and_then(|v| {
                    v.parts_of_title
                        .get(usize::from(t.vts_title_number).wrapping_sub(1))
                });
            let details = (1..)
                .zip(parts.map(Vec::as_slice).unwrap_or_default())
                .map(|(c, p)| {
                    format!(
                        "Chapter {c}: {} program {}",
                        title_pgc_key(t.title_set, p.pgc_number),
                        p.program_number
                    )
                })
                .collect();
            TreeRow {
                label: format!(
                    "Title {ttn}: VTS {} title {}, {} chapter(s), {} angle(s), {}",
                    t.title_set,
                    t.vts_title_number,
                    t.chapter_count,
                    t.angle_count,
                    format_millis(title_millis(disc, i))
                ),
                skip: Some(SkipTarget::Title(ttn)),
                details,
            }
        })
        .collect();
    TreeSection {
        label: "Titles".to_owned(),
        rows,
    }
}

fn menu_section(label: &str, domain: &str, table: Option<&MenuPgcTable>) -> TreeSection {
    let rows = table
        .iter()
        .flat_map(|t| (1..).zip(&t.language_units))
        .flat_map(|(lu, unit)| {
            (1..)
                .zip(&unit.pgcs)
                .map(move |(pgcn, e)| pgc_row(menu_pgc_key(domain, lu, pgcn), e))
        })
        .collect();
    TreeSection {
        label: label.to_owned(),
        rows,
    }
}

fn pgc_row(key: String, e: &PgcEntry) -> TreeRow {
    let role = match e.kind {
        PgcKind::Title {
            entry: true,
            vts_title_number,
        } => format!("entry of VTS title {vts_title_number}"),
        PgcKind::Title { .. } => "title PGC".to_owned(),
        PgcKind::Menu { entry: true, menu } => format!("{} menu", menu_name(menu)),
        PgcKind::Menu { .. } => "menu PGC".to_owned(),
    };
    let p = &e.pgc;
    let still = match p.still_time {
        0 => String::new(),
        255 => ", still (infinite)".to_owned(),
        s => format!(", still {s} s"),
    };
    TreeRow {
        label: format!(
            "{key}: {role}, {} cell(s), {}{still}",
            p.cells.len(),
            format_millis(p.playback_time.as_millis())
        ),
        skip: Some(SkipTarget::Pgc(key)),
        details: cell_lines(p),
    }
}

/// `cell 2: v1c3, 0:00:12, angle block`.
fn cell_lines(p: &Pgc) -> Vec<String> {
    (1..)
        .zip(p.cells.iter().zip(&p.cell_positions))
        .map(|(n, (cell, pos))| {
            let angle = if cell.block_type == BlockType::Angle {
                ", angle block"
            } else {
                ""
            };
            format!(
                "cell {n}: v{}c{}, {}{angle}",
                pos.vob_id,
                pos.cell_id,
                format_millis(cell.playback_time.as_millis())
            )
        })
        .collect()
}

pub fn menu_name(menu: MenuType) -> &'static str {
    match menu {
        MenuType::Title => "title",
        MenuType::Root => "root",
        MenuType::Subpicture => "subpicture",
        MenuType::Audio => "audio",
        MenuType::Angle => "angle",
        MenuType::Chapter => "chapter",
        MenuType::Other(_) => "other",
    }
}
