//! Folder and ISO 9660 backends, auto-detection, VOB set reads and the
//! UDF-only image error.

mod common;

use std::io::Cursor;
use std::path::PathBuf;

use common::fixture_disc::fixture_files;
use common::iso_image_builder::{iso_with_video_ts, udf_only_image};
use common::{MemorySource, ScratchDir};
use dvd_parser::source::{DvdSource, FolderSource, Iso9660Source, VobSet, VobSetKind};
use dvd_parser::{ParseError, open_and_parse, parse_disc};

fn iso_source() -> Iso9660Source<Cursor<Vec<u8>>> {
    let image = iso_with_video_ts(&fixture_files(), &["VTS_01_1.VOB"]);
    Iso9660Source::from_reader(Cursor::new(image), PathBuf::from("fixture.iso")).expect("ISO opens")
}

#[test]
fn folder_parse_equals_iso_parse_equals_memory_parse() {
    let scratch = ScratchDir::new("iso-equals-folder");
    // Lower-case directory and file names: lookups must ignore case.
    let lower = fixture_files()
        .into_iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .collect();
    scratch.write_files("disc/video_ts", &lower);
    let iso_path = scratch.path().join("disc.iso");
    std::fs::write(
        &iso_path,
        iso_with_video_ts(&fixture_files(), &["VTS_01_1.VOB"]),
    )
    .unwrap();

    let from_parent = open_and_parse(&scratch.path().join("disc")).expect("parent folder parses");
    let from_folder = open_and_parse(&scratch.path().join("disc/video_ts")).expect("folder parses");
    let from_iso = open_and_parse(&iso_path).expect("ISO parses");
    let from_memory = parse_disc(&MemorySource(fixture_files())).unwrap();
    assert_eq!(from_folder, from_parent);
    assert_eq!(from_folder, from_iso);
    assert_eq!(from_folder, from_memory);
}

#[test]
fn backends_list_the_same_files() {
    let scratch = ScratchDir::new("list-files");
    let dir = scratch.write_files("VIDEO_TS", &fixture_files());
    let folder = FolderSource::open(&dir).unwrap();
    let expected: Vec<String> = fixture_files().keys().cloned().collect();
    assert_eq!(folder.list_files(), expected);
    assert_eq!(iso_source().list_files(), expected);
    assert_eq!(iso_source().file_size("vts_01_0.ifo").unwrap(), 9 * 2048);
}

#[test]
fn vob_set_spans_title_parts_in_order() {
    let iso = iso_source();
    let set = VobSet::open(&iso, VobSetKind::VtsTitle(1)).unwrap();
    assert_eq!(set.parts.len(), 2);
    assert_eq!(set.total_sectors(), 4);
    // Sectors 1..=3 cross from VTS_01_1.VOB into VTS_01_2.VOB.
    let mut buf = vec![0u8; 3 * 2048];
    iso.read_vob_sectors(VobSetKind::VtsTitle(1), 1, &mut buf)
        .unwrap();
    let tags: Vec<u8> = buf.chunks(2048).map(|s| s[0]).collect();
    assert_eq!(tags, vec![0x31, 0x40, 0x41]);
    let mut menu = vec![0u8; 2048];
    iso.read_vob_sectors(VobSetKind::VtsMenu(1), 1, &mut menu)
        .unwrap();
    assert_eq!(menu[0], 0x21);
    iso.read_vob_sectors(VobSetKind::VmgMenu, 0, &mut menu)
        .unwrap();
    assert_eq!(menu[0], 0x10);
}

#[test]
fn vob_reads_outside_the_set_fail() {
    let iso = iso_source();
    let mut buf = vec![0u8; 2 * 2048];
    assert!(
        iso.read_vob_sectors(VobSetKind::VtsTitle(1), 3, &mut buf)
            .is_err()
    );
    assert!(
        iso.read_vob_sectors(VobSetKind::VtsTitle(2), 0, &mut buf[..2048])
            .is_err()
    );
    assert!(
        iso.read_vob_sectors(VobSetKind::VtsTitle(1), 0, &mut buf[..100])
            .is_err()
    );
}

#[test]
fn reads_past_end_of_file_fail_in_both_backends() {
    let scratch = ScratchDir::new("read-past-end");
    let dir = scratch.write_files("VIDEO_TS", &fixture_files());
    let folder = FolderSource::open(&dir).unwrap();
    let mut buf = [0u8; 16];
    for source in [&folder as &dyn DvdSource, &iso_source()] {
        assert!(
            source
                .read_at("VIDEO_TS.IFO", 7 * 2048 - 8, &mut buf)
                .is_err()
        );
        assert!(source.read_at("VIDEO_TS.IFO", u64::MAX, &mut buf).is_err());
        assert!(matches!(
            source.read_at("NOPE.IFO", 0, &mut buf),
            Err(ParseError::FileNotFound { .. })
        ));
    }
}

#[test]
fn udf_only_image_is_rejected_clearly() {
    let err = Iso9660Source::from_reader(Cursor::new(udf_only_image()), PathBuf::from("udf.iso"))
        .unwrap_err();
    assert!(matches!(err, ParseError::UdfOnlyImage { .. }), "{err}");
    assert!(err.to_string().contains("UDF-only"));
}

#[test]
fn non_dvd_inputs_are_rejected() {
    let blank = vec![0u8; 40 * 2048];
    let err =
        Iso9660Source::from_reader(Cursor::new(blank), PathBuf::from("blank.iso")).unwrap_err();
    assert!(matches!(err, ParseError::NotDvdSource { .. }), "{err}");
    let tiny = Iso9660Source::from_reader(Cursor::new(vec![1u8; 10]), PathBuf::from("tiny.iso"));
    assert!(tiny.is_err());
    let scratch = ScratchDir::new("not-dvd");
    let err = FolderSource::open(scratch.path()).unwrap_err();
    assert!(matches!(err, ParseError::NotDvdSource { .. }), "{err}");
}
