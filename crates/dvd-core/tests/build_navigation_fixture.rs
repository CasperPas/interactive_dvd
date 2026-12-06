//! `build_navigation` on the parser's hand-built fixture disc: snapshot of
//! the whole manifest, plus the facts the VM relies on.
//!
//! Regenerate the snapshot with `UPDATE_SNAPSHOTS=1 cargo test -p dvd-core
//! --test build_navigation_fixture` and review the diff.

#[path = "../../dvd-parser/tests/common/mod.rs"]
mod parser_fixtures;

use dvd_core::manifest::{Manifest, PgcEntry, TimelineUnit, build_navigation};
use dvd_core::vm::{Command, Event, Interpreter, Jump};
use parser_fixtures::MemorySource;
use parser_fixtures::fixture_disc::fixture_files;

const SNAPSHOT: &str = "tests/snapshots/fixture_navigation.json";

fn fixture_manifest() -> Manifest {
    let disc = dvd_parser::parse_disc(&MemorySource(fixture_files())).expect("fixture parses");
    build_navigation(&disc)
}

#[test]
fn manifest_matches_snapshot() {
    let json = serde_json::to_string_pretty(&fixture_manifest()).unwrap() + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &json).unwrap();
    }
    let expected = std::fs::read_to_string(&path)
        .expect("snapshot exists")
        .replace("\r\n", "\n");
    assert_eq!(json, expected, "manifest differs from {SNAPSHOT}");
    let back: Manifest = serde_json::from_str(&json).unwrap();
    assert_eq!(back, fixture_manifest(), "JSON round trip");
}

#[test]
fn navigation_facts() {
    let m = fixture_manifest();
    assert_eq!(
        (m.format_version.as_str(), m.timeline_unit),
        ("1.1", TimelineUnit::Sectors)
    );
    assert_eq!(m.first_play_pgc.as_deref(), Some("fp"));
    assert_eq!(m.titles.len(), 1);
    assert_eq!(m.titles[0].ptt.len(), 2);
    assert_eq!(
        (m.titles[0].ptt[1].pgc.as_str(), m.titles[0].ptt[1].pg),
        ("vts1t/pgc1", 2)
    );
    let title = &m.pgcs["vts1t/pgc1"];
    assert_eq!(title.entry, Some(PgcEntry::Title(1)));
    assert_eq!(title.cells[1].cell_ref, "vts1t/v1c2");
    assert!(matches!(
        title.post[0].decoded,
        Command::Jump {
            jump: Jump::JumpTt { ttn: 1 },
            ..
        }
    ));
    assert_eq!(m.pgcs["vmgm/lu1/pgc1"].entry, Some(PgcEntry::Menu(2)));
    assert_eq!(m.pgcs["vts1m/lu1/pgc1"].entry, Some(PgcEntry::Menu(3)));
    let unit = m.timeline["vts1t/v1c2"];
    assert_eq!((unit.start, unit.end), (1.0, 4.0));
    assert_eq!(m.domains["vts1m"].menu_languages.len(), 1);
    assert_eq!(m.parental_masks.len(), 8);
}

#[test]
fn fixture_first_play_runs_on_the_vm() {
    let mut vm = Interpreter::new(fixture_manifest(), 0);
    let actions = vm.step(Event::Start);
    // First play has no cells: pre-commands, then its post-command JumpTT 1.
    assert!(!actions.is_empty());
    assert_eq!(vm.state().registers.gprm(5), 0x2000);
}
