//! Corpus test, skipped unless `IDVD_CORPUS` names a directory of discs.
//!
//! Each entry of `IDVD_CORPUS` that is a directory holding `VIDEO_TS` (or
//! being one) or an `.iso`/`.nrg` file counts as a disc; other entries are skipped.
//! For every disc: the parse succeeds, every PGC cell's (VOB ID, Cell ID) is
//! in the domain's C_ADT, every cell and C_ADT sector range lies inside the
//! domain's VOB set, and each C_ADT range starts with an MPEG pack header.

use std::path::{Path, PathBuf};

use dvd_parser::model::{CellAddress, PgcEntry};
use dvd_parser::source::{DvdSource, VobSet, VobSetKind};
use dvd_parser::{open, parse_disc};

/// MPEG program stream pack start code.
const PACK_START: [u8; 4] = [0x00, 0x00, 0x01, 0xBA];

fn corpus_discs(root: &Path) -> Vec<PathBuf> {
    let mut discs: Vec<PathBuf> = std::fs::read_dir(root)
        .expect("IDVD_CORPUS is readable")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let is_disc_image = p.extension().is_some_and(|e| {
                e.eq_ignore_ascii_case("iso") || e.eq_ignore_ascii_case("nrg")
            });
            let has_video_ts = p.is_dir()
                && (p
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("VIDEO_TS"))
                    || std::fs::read_dir(p).is_ok_and(|mut d| {
                        d.any(|e| e.is_ok_and(|e| e.file_name().eq_ignore_ascii_case("VIDEO_TS")))
                    }));
            (p.is_file() && is_disc_image) || has_video_ts
        })
        .collect();
    discs.sort();
    discs
}

/// Checks one domain: PGC cells against C_ADT, ranges against the VOB set.
fn check_domain(
    source: &dyn DvdSource,
    label: &str,
    kind: VobSetKind,
    pgcs: &[&PgcEntry],
    addresses: &[CellAddress],
) -> Vec<String> {
    let mut problems = Vec::new();
    let set = VobSet::open(source, kind).expect("VOB set opens");
    let total = set.total_sectors();
    for (n, entry) in pgcs.iter().enumerate() {
        for (c, (cell, pos)) in entry
            .pgc
            .cells
            .iter()
            .zip(&entry.pgc.cell_positions)
            .enumerate()
        {
            let at = format!("{label} PGC {} cell {}", n + 1, c + 1);
            if !addresses
                .iter()
                .any(|a| a.vob_id == pos.vob_id && a.cell_id == pos.cell_id)
            {
                problems.push(format!(
                    "{at}: v{}c{} not in C_ADT",
                    pos.vob_id, pos.cell_id
                ));
            }
            if cell.first_sector > cell.last_sector || cell.last_sector >= total {
                problems.push(format!(
                    "{at}: sectors {}..={} outside VOB set of {total}",
                    cell.first_sector, cell.last_sector
                ));
            }
        }
    }
    let mut pack = vec![0u8; 2048];
    for a in addresses {
        if a.last_sector >= total {
            problems.push(format!(
                "{label} C_ADT v{}c{} ends at {} beyond {total}",
                a.vob_id, a.cell_id, a.last_sector
            ));
            continue;
        }
        set.read_sectors(source, a.first_sector, &mut pack)
            .expect("sector read");
        if pack[..4] != PACK_START {
            problems.push(format!(
                "{label} C_ADT v{}c{} does not start with a pack header",
                a.vob_id, a.cell_id
            ));
        }
    }
    problems
}

#[test]
fn corpus_discs_parse_and_are_consistent() {
    let Some(root) = std::env::var_os("IDVD_CORPUS") else {
        eprintln!("IDVD_CORPUS not set; corpus test skipped");
        return;
    };
    let discs = corpus_discs(Path::new(&root));
    assert!(
        !discs.is_empty(),
        "no disc found under {}",
        PathBuf::from(&root).display()
    );
    let mut problems = Vec::new();
    for path in &discs {
        let source = open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let disc =
            parse_disc(source.as_ref()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        eprintln!(
            "{}: {} titles, {} title sets, warnings {:?}",
            path.display(),
            disc.vmg.titles.len(),
            disc.title_sets.len(),
            disc.warnings
        );
        let vmg_menus: Vec<&PgcEntry> = disc
            .vmg
            .menus
            .iter()
            .flat_map(|m| &m.language_units)
            .flat_map(|u| &u.pgcs)
            .collect();
        problems.extend(check_domain(
            source.as_ref(),
            "VMGM",
            VobSetKind::VmgMenu,
            &vmg_menus,
            &disc.vmg.menu_cell_addresses,
        ));
        for vts in &disc.title_sets {
            let menus: Vec<&PgcEntry> = vts
                .menus
                .iter()
                .flat_map(|m| &m.language_units)
                .flat_map(|u| &u.pgcs)
                .collect();
            let titles: Vec<&PgcEntry> = vts.title_pgcs.iter().collect();
            let n = vts.number;
            problems.extend(check_domain(
                source.as_ref(),
                &format!("VTS {n} menu"),
                VobSetKind::VtsMenu(n),
                &menus,
                &vts.menu_cell_addresses,
            ));
            problems.extend(check_domain(
                source.as_ref(),
                &format!("VTS {n} title"),
                VobSetKind::VtsTitle(n),
                &titles,
                &vts.title_cell_addresses,
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "corpus problems:\n{}",
        problems.join("\n")
    );
}
