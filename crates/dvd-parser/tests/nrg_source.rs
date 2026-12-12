//! Nero NRG backend: parity with folder/ISO/memory parses across the
//! supported sector layouts, disc-absolute LBAs behind audio tracks,
//! content sniffing, and clean rejection of malformed images.

mod common;

use std::io::Cursor;
use std::path::PathBuf;

use common::fixture_disc::fixture_files;
use common::iso_image_builder::{iso_with_video_ts, udf_only_image};
use common::nrg_image_builder::{NrgSpec, SectorLayout, nrg_audio_only, nrg_from_iso};
use common::{MemorySource, ScratchDir};
use dvd_parser::source::{DvdSource, Iso9660Source, VobSet, VobSetKind};
use dvd_parser::{ParseError, open, open_and_parse, parse_disc};

fn fixture_iso() -> Vec<u8> {
    iso_with_video_ts(&fixture_files(), &["VTS_01_1.VOB"])
}

fn write_bytes(scratch: &ScratchDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = scratch.path().join(name);
    std::fs::write(&path, bytes).expect("write nrg fixture");
    path
}

fn expected_disc() -> dvd_parser::Disc {
    parse_disc(&MemorySource(fixture_files())).unwrap()
}

#[test]
fn builder_output_is_not_a_plain_iso() {
    let nrg = nrg_from_iso(
        &fixture_iso(),
        &NrgSpec { layout: SectorLayout::Mode1Raw2448, ..Default::default() },
    );
    assert!(Iso9660Source::from_reader(Cursor::new(nrg), PathBuf::from("wrapped.iso")).is_err());
}

#[test]
fn nrg_parses_equal_to_folder_iso_and_memory() {
    let scratch = ScratchDir::new("nrg-parity");
    let layouts = [
        SectorLayout::Cooked2048,
        SectorLayout::Mode1Raw2352,
        SectorLayout::Mode2Form1Raw2352,
        SectorLayout::Mode1Raw2448,
        SectorLayout::Form1SubHeader2336,
    ];
    for layout in layouts {
        let nrg = nrg_from_iso(&fixture_iso(), &NrgSpec { layout, ..Default::default() });
        let path = write_bytes(&scratch, "disc.nrg", &nrg);
        let disc = open_and_parse(&path).unwrap_or_else(|e| panic!("{layout:?}: {e}"));
        assert_eq!(disc, expected_disc(), "{layout:?}");
    }
}

#[test]
fn nrg_vob_set_reads_span_title_parts() {
    let scratch = ScratchDir::new("nrg-vobset");
    for layout in [SectorLayout::Cooked2048, SectorLayout::Mode1Raw2448] {
        let nrg = nrg_from_iso(&fixture_iso(), &NrgSpec { layout, ..Default::default() });
        let path = write_bytes(&scratch, "disc.nrg", &nrg);
        let source = open(&path).unwrap();
        assert_eq!(source.list_files(), fixture_files().keys().cloned().collect::<Vec<_>>());
        let set = VobSet::open(source.as_ref(), VobSetKind::VtsTitle(1)).unwrap();
        assert_eq!(set.total_sectors(), 4, "{layout:?}");
        let mut buf = vec![0u8; 3 * 2048];
        source.read_vob_sectors(VobSetKind::VtsTitle(1), 1, &mut buf).unwrap();
        let tags: Vec<u8> = buf.chunks(2048).map(|s| s[0]).collect();
        assert_eq!(tags, vec![0x31, 0x40, 0x41], "{layout:?}");
    }
}

#[test]
fn nrg_reads_at_odd_offsets_match_memory() {
    let scratch = ScratchDir::new("nrg-odd-reads");
    let nrg = nrg_from_iso(
        &fixture_iso(),
        &NrgSpec { layout: SectorLayout::Mode1Raw2448, ..Default::default() },
    );
    let path = write_bytes(&scratch, "disc.nrg", &nrg);
    let source = open(&path).unwrap();
    let memory = MemorySource(fixture_files());
    for (offset, len) in [(0u64, 100usize), (2047, 100), (4000, 96), (4093, 3)] {
        let mut from_nrg = vec![0u8; len];
        let mut from_memory = vec![0u8; len];
        source.read_at("VTS_01_1.VOB", offset, &mut from_nrg).unwrap();
        memory.read_at("VTS_01_1.VOB", offset, &mut from_memory).unwrap();
        assert_eq!(from_nrg, from_memory, "offset {offset}");
    }
    // Past the virtual end fails like the ISO backend.
    let mut buf = [0u8; 16];
    assert!(source.read_at("VIDEO_TS.IFO", 7 * 2048 - 8, &mut buf).is_err());
}

#[test]
fn nrg_data_track_behind_audio_uses_absolute_lbas() {
    // Sample shape: audio tracks first, data track in a later session,
    // ISO extents disc-absolute (builder shifts them by the base).
    let scratch = ScratchDir::new("nrg-mixed-mode");
    let nrg = nrg_from_iso(
        &fixture_iso(),
        &NrgSpec {
            layout: SectorLayout::Mode1Raw2448,
            audio_sectors: vec![600, 400],
            pregap: 3,
            ..Default::default()
        },
    );
    let path = write_bytes(&scratch, "mixed.nrg", &nrg);
    assert_eq!(open_and_parse(&path).unwrap(), expected_disc());
}

#[test]
fn nrg_v1_footer_variant_parses() {
    let scratch = ScratchDir::new("nrg-v1");
    let nrg = nrg_from_iso(
        &fixture_iso(),
        &NrgSpec { version2: false, ..Default::default() },
    );
    let path = write_bytes(&scratch, "old.nrg", &nrg);
    assert_eq!(open_and_parse(&path).unwrap(), expected_disc());
}

#[test]
fn open_sniffs_content_not_extension() {
    let scratch = ScratchDir::new("nrg-sniff");
    let nrg = nrg_from_iso(&fixture_iso(), &NrgSpec::default());
    let as_iso = write_bytes(&scratch, "actually-nrg.iso", &nrg);
    assert_eq!(open_and_parse(&as_iso).unwrap(), expected_disc());
    let as_nrg = write_bytes(&scratch, "actually-iso.nrg", &fixture_iso());
    assert_eq!(open_and_parse(&as_nrg).unwrap(), expected_disc());
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack.windows(needle.len()).position(|w| w == needle).expect("pattern present")
}

#[test]
fn malformed_nrg_inputs_are_rejected_cleanly() {
    let scratch = ScratchDir::new("nrg-negative");
    let good = nrg_from_iso(&fixture_iso(), &NrgSpec::default());
    let first_chunk = u64::from_be_bytes(good[good.len() - 8..].try_into().unwrap());

    let cases: Vec<(String, Vec<u8>, &str)> = vec![
        ("tiny".to_string(), b"garbage!!!".to_vec(), "not a DVD-Video source"),
        {
            let mut bad = good.clone();
            let at = bad.len() - 8;
            bad[at..].copy_from_slice(&u64::MAX.to_be_bytes());
            ("footer-past-eof".to_string(), bad, "footer offset points past")
        },
        {
            let mut bad = good.clone();
            let at = first_chunk as usize + 4;
            bad[at..at + 4].copy_from_slice(&0x7FFF_FFFFu32.to_be_bytes());
            ("chunk-past-footer".to_string(), bad, "runs past the footer")
        },
        {
            let mut bad = good.clone();
            let at = find(&bad, b"END!");
            bad[at..at + 4].copy_from_slice(b"XXXX");
            ("no-end".to_string(), bad, "no END! chunk")
        },
        {
            let mut bad = good.clone();
            let dao = find(&bad, b"DAOX");
            let at = dao + 8 + 22 + 34;
            bad[at..at + 8].copy_from_slice(&(first_chunk + 2048).to_be_bytes());
            ("track-end".to_string(), bad, "ends at")
        },
        {
            let mut bad = good.clone();
            let dao = find(&bad, b"DAOX");
            let at = dao + 4;
            bad[at..at + 4].copy_from_slice(&17u32.to_be_bytes());
            ("liar-count".to_string(), bad, "does not fit whole track entries")
        },
    ];
    for (name, bytes, needle) in cases {
        let path = write_bytes(&scratch, &format!("{name}.nrg"), &bytes);
        let err = open(&path).unwrap_err();
        assert!(err.to_string().contains(needle), "{name}: expected {needle:?} in {err}");
    }
}

#[test]
fn unsupported_nrg_variants_are_rejected_clearly() {
    let scratch = ScratchDir::new("nrg-unsupported");

    let form2 = nrg_from_iso(
        &fixture_iso(),
        &NrgSpec { layout: SectorLayout::Mode2Form2Raw2352, ..Default::default() },
    );
    let path = write_bytes(&scratch, "form2.nrg", &form2);
    let err = open(&path).unwrap_err();
    assert!(err.to_string().contains("Form 2"), "{err}");

    let bad_size = nrg_from_iso(
        &fixture_iso(),
        &NrgSpec { sector_size_override: Some(2324), ..Default::default() },
    );
    let path = write_bytes(&scratch, "badsize.nrg", &bad_size);
    let err = open(&path).unwrap_err();
    assert!(err.to_string().contains("unsupported NRG sector size"), "{err}");

    let audio_only = nrg_audio_only(&NrgSpec { audio_sectors: vec![10, 10], ..Default::default() });
    let path = write_bytes(&scratch, "audio.nrg", &audio_only);
    let err = open(&path).unwrap_err();
    assert!(err.to_string().contains("no data track"), "{err}");

    let tao = nrg_from_iso(&fixture_iso(), &NrgSpec { tao: true, ..Default::default() });
    let path = write_bytes(&scratch, "tao.nrg", &tao);
    let err = open(&path).unwrap_err();
    assert!(err.to_string().contains("track-at-once"), "{err}");
}

#[test]
fn udf_only_image_inside_nrg_reports_udf_only() {
    let scratch = ScratchDir::new("nrg-udf");
    let nrg = nrg_from_iso(&udf_only_image(), &NrgSpec::default());
    let path = write_bytes(&scratch, "udf.nrg", &nrg);
    let err = open(&path).unwrap_err();
    assert!(matches!(err, ParseError::UdfOnlyImage { .. }), "{err}");
}

#[test]
fn garbage_footer_falls_back_to_iso_and_fails_there() {
    let scratch = ScratchDir::new("nrg-garbage-footer");
    let mut nrg = nrg_from_iso(
        &fixture_iso(),
        &NrgSpec { layout: SectorLayout::Mode1Raw2448, ..Default::default() },
    );
    let tail_start = nrg.len() - 12;
    for byte in &mut nrg[tail_start..] {
        *byte = 0;
    }
    let path = write_bytes(&scratch, "garbage.nrg", &nrg);
    let err = open(&path).unwrap_err();
    assert!(matches!(err, ParseError::NotDvdSource { .. }), "{err}");
}
