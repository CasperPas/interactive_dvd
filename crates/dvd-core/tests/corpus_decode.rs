//! Corpus check, skipped unless `IDVD_CORPUS` names a directory of discs:
//! every navigation command of every disc (PGC pre/post/cell commands and
//! the button commands of every menu VOBU's NAV pack) decodes to a known
//! instruction; the test lists every raw pattern that decodes to `Unknown`.
//! It also checks that the navigation manifest builds and round-trips
//! through JSON.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use dvd_core::manifest::{Manifest, build_navigation};
use dvd_core::vm::{Command, VmCommand};
use dvd_parser::source::{DvdSource, VobSet, VobSetKind};
use dvd_parser::vob::{parse_pci, split_nav_pack};

fn corpus_discs(root: &Path) -> Vec<PathBuf> {
    let mut discs: Vec<PathBuf> = std::fs::read_dir(root)
        .expect("IDVD_CORPUS is readable")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let iso = p.extension().is_some_and(|e| {
                e.eq_ignore_ascii_case("iso") || e.eq_ignore_ascii_case("nrg")
            });
            let folder = p.is_dir()
                && (p
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("VIDEO_TS"))
                    || std::fs::read_dir(p).is_ok_and(|mut d| {
                        d.any(|e| e.is_ok_and(|e| e.file_name().eq_ignore_ascii_case("VIDEO_TS")))
                    }));
            (p.is_file() && iso) || folder
        })
        .collect();
    discs.sort();
    discs
}

/// Raw bytes of every button command in the NAV packs of a menu VOB set.
fn menu_button_commands(source: &dyn DvdSource, kind: VobSetKind, vobus: &[u32]) -> Vec<[u8; 8]> {
    let set = VobSet::open(source, kind).expect("menu VOB set opens");
    let mut buf = vec![0u8; 2048];
    let mut found = Vec::new();
    for &sector in vobus {
        set.read_sectors(source, sector, &mut buf)
            .expect("NAV pack sector reads");
        let highlight = split_nav_pack(&buf)
            .and_then(|n| parse_pci(n.pci))
            .and_then(|p| p.highlight);
        found.extend(
            highlight
                .into_iter()
                .flat_map(|h| h.buttons)
                .map(|b| b.command.0),
        );
    }
    found
}

#[test]
fn corpus_commands_decode_without_unknowns() {
    let Ok(root) = std::env::var("IDVD_CORPUS") else {
        eprintln!("IDVD_CORPUS not set; corpus decode test skipped");
        return;
    };
    let mut unknown = BTreeSet::new();
    for disc_path in corpus_discs(Path::new(&root)) {
        let source = dvd_parser::open(&disc_path).expect("source opens");
        let disc = dvd_parser::parse_disc(source.as_ref()).expect("disc parses");
        let manifest = build_navigation(&disc);
        let json = serde_json::to_string(&manifest).expect("manifest serialises");
        let back: Manifest = serde_json::from_str(&json).expect("manifest deserialises");
        assert_eq!(
            back,
            manifest,
            "{}: manifest JSON round trip",
            disc_path.display()
        );

        let mut commands: Vec<VmCommand> = manifest
            .pgcs
            .values()
            .flat_map(|p| p.pre.iter().chain(&p.post).chain(&p.cell_cmds).copied())
            .collect();
        let mut menus = vec![(VobSetKind::VmgMenu, disc.vmg.menu_vobu_addresses.clone())];
        menus.extend(
            disc.title_sets
                .iter()
                .map(|v| (VobSetKind::VtsMenu(v.number), v.menu_vobu_addresses.clone())),
        );
        for (kind, vobus) in menus {
            let raw = menu_button_commands(source.as_ref(), kind, &vobus);
            commands.extend(raw.into_iter().map(VmCommand::new));
        }
        eprintln!(
            "{}: {} commands checked",
            disc_path.display(),
            commands.len()
        );
        for c in commands {
            if matches!(c.decoded, Command::Unknown { .. }) {
                unknown.insert(format!("{}: {}", disc_path.display(), c.hex()));
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "commands decoding to Unknown:\n{}",
        Vec::from_iter(unknown).join("\n")
    );
}
