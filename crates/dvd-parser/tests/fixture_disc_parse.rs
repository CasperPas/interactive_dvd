//! Parses the hand-built fixture disc and checks every table lands in the model.

mod common;

use common::MemorySource;
use common::fixture_disc::{TITLE_CELLS, fixture_files};
use common::ifo_fixture_builder::{CELL_COMMAND, POST_COMMAND, PRE_COMMAND};
use dvd_parser::model::{
    AspectRatio, AudioCoding, BlockMode, Command, Disc, FrameRate, MenuType, PgcKind, PlaybackMode,
    TvStandard,
};
use dvd_parser::parse_disc;

fn fixture() -> Disc {
    parse_disc(&MemorySource(fixture_files())).expect("fixture parses")
}

#[test]
fn video_manager_header_and_titles() {
    let disc = fixture();
    assert!(disc.warnings.is_empty(), "{:?}", disc.warnings);
    let h = &disc.vmg.header;
    assert_eq!((h.version, h.title_set_count), (0x11, 1));
    assert_eq!(h.provider_id, "FIXTURE");
    assert_eq!(disc.vmg.titles.len(), 1);
    let t = &disc.vmg.titles[0];
    assert_eq!(
        (
            t.angle_count,
            t.chapter_count,
            t.title_set,
            t.vts_title_number
        ),
        (1, 2, 1, 1)
    );
    assert_eq!(t.title_set_start_sector, 30);
}

#[test]
fn first_play_pgc_keeps_raw_commands() {
    let fp = fixture().vmg.first_play_pgc.expect("first-play PGC");
    assert_eq!(fp.cell_count, 0);
    assert_eq!(fp.commands.pre, vec![Command(PRE_COMMAND)]);
    assert_eq!(fp.commands.post, vec![Command(POST_COMMAND)]);
    assert_eq!(fp.commands.cell, vec![Command(CELL_COMMAND)]);
    assert_eq!(Command(PRE_COMMAND).to_string(), "7100000520000000");
}

#[test]
fn menus_parental_and_title_set_attributes() {
    let disc = fixture();
    let menus = disc.vmg.menus.as_ref().expect("VMGM PGCI_UT");
    assert_eq!(menus.language_units.len(), 1);
    let unit = &menus.language_units[0];
    assert_eq!((unit.language.as_str(), unit.menu_existence), ("en", 0x80));
    assert_eq!(
        unit.pgcs[0].kind,
        PgcKind::Menu {
            entry: true,
            menu: MenuType::Title
        }
    );

    let ptl = disc.vmg.parental_management.as_ref().expect("PTL_MAIT");
    assert_eq!(ptl.title_set_count, 1);
    assert_eq!(ptl.countries[0].country_code, "US");
    assert_eq!(ptl.countries[0].levels[0], vec![1, 0x100]);
    assert_eq!(ptl.countries[0].levels[7], vec![8, 0x800]);

    assert_eq!(disc.vmg.title_set_attributes.len(), 1);
    let atr = &disc.vmg.title_set_attributes[0];
    assert_eq!(atr.title_streams.audio[0].coding, AudioCoding::Ac3);
    assert_eq!(
        atr.title_streams.subpicture[0].language.as_deref(),
        Some("fr")
    );
    assert_eq!(disc.vmg.menu_cell_addresses.len(), 1);
    assert_eq!(disc.vmg.menu_vobu_addresses, vec![0]);
}

#[test]
fn title_set_tables() {
    let disc = fixture();
    let vts = &disc.title_sets[0];
    assert_eq!(vts.number, 1);
    assert_eq!(vts.parts_of_title.len(), 1);
    let ptts: Vec<_> = vts.parts_of_title[0]
        .iter()
        .map(|p| (p.pgc_number, p.program_number))
        .collect();
    assert_eq!(ptts, vec![(1, 1), (1, 2)]);
    assert_eq!(
        vts.title_pgcs[0].kind,
        PgcKind::Title {
            entry: true,
            vts_title_number: 1
        }
    );
    let menu = &vts.menus.as_ref().expect("VTSM PGCI_UT").language_units[0].pgcs[0];
    assert_eq!(
        menu.kind,
        PgcKind::Menu {
            entry: true,
            menu: MenuType::Root
        }
    );
    assert_eq!(vts.time_maps.len(), 1);
    assert_eq!(vts.time_maps[0].time_unit_seconds, 10);
    assert!(vts.time_maps[0].entries[1].discontinuity);
    assert_eq!(vts.time_maps[0].entries[1].sector, 2);
    assert_eq!(vts.title_cell_addresses.len(), 2);
    assert_eq!(vts.title_vobu_addresses, vec![0, 1, 2]);
    let v = &vts.title_streams.video;
    assert_eq!(
        (v.standard, v.aspect_ratio),
        (TvStandard::Ntsc, AspectRatio::SixteenByNine)
    );
    assert_eq!(vts.title_streams.audio[0].language.as_deref(), Some("en"));
    assert_eq!(
        vts.menu_streams
            .subpicture
            .as_ref()
            .and_then(|s| s.language.as_deref()),
        Some("en")
    );
}

#[test]
fn title_pgc_fields() {
    let disc = fixture();
    let pgc = &disc.title_sets[0].title_pgcs[0].pgc;
    assert_eq!((pgc.program_count, pgc.cell_count), (2, 2));
    assert_eq!(pgc.playback_time.frame_rate, FrameRate::Fps29_97);
    assert_eq!(
        (pgc.playback_time.minutes, pgc.playback_time.seconds),
        (1, 30)
    );
    assert_eq!(pgc.prohibited_user_ops, 1);
    assert!(pgc.audio_control[0].available);
    assert!(!pgc.audio_control[1].available);
    let sp = pgc.subpicture_control[0];
    assert_eq!(
        (
            sp.available,
            sp.four_by_three,
            sp.wide,
            sp.letterbox,
            sp.pan_scan
        ),
        (true, 0, 1, 2, 3)
    );
    assert_eq!(
        (pgc.next_pgc, pgc.prev_pgc, pgc.goup_pgc, pgc.still_time),
        (0, 0, 1, 5)
    );
    assert_eq!(
        pgc.playback_mode,
        PlaybackMode::Shuffle { program_count: 4 }
    );
    assert_eq!(pgc.palette.len(), 16);
    assert_eq!(
        (pgc.palette[15].y, pgc.palette[15].cr, pgc.palette[15].cb),
        (0x1F, 0x80, 0x80)
    );
    assert_eq!(pgc.program_map, vec![1, 2]);
    assert_eq!(pgc.cells[0].block_mode, BlockMode::NotInBlock);
    assert!(pgc.cells[0].seamless_play);
    assert!(pgc.cells[1].stc_discontinuity);
    assert_eq!(pgc.cells[1].command_number, 1);
    assert_eq!(
        (pgc.cells[1].first_sector, pgc.cells[1].last_sector),
        (1, 3)
    );
    let positions: Vec<_> = pgc
        .cell_positions
        .iter()
        .map(|p| (p.vob_id, p.cell_id))
        .collect();
    assert_eq!(
        positions,
        TITLE_CELLS.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>()
    );
}

#[test]
fn json_dump_contains_hex_commands() {
    let json = serde_json::to_string(&fixture()).expect("serialises");
    assert!(json.contains("\"7100000520000000\""));
    assert!(json.contains("\"vts_title_number\":1"));
}
