//! `.BUP` fallback, structural validation and robustness against malformed IFOs.

mod common;

use common::MemorySource;
use common::fixture_disc::fixture_files;
use dvd_parser::{ParseError, parse_disc};

#[test]
fn bad_identifier_falls_back_to_backup() {
    let mut files = fixture_files();
    files.get_mut("VTS_01_0.IFO").unwrap()[0..12].copy_from_slice(b"NOT-A-VTS-ID");
    let disc = parse_disc(&MemorySource(files)).expect("backup used");
    let clean = parse_disc(&MemorySource(fixture_files())).unwrap();
    assert_eq!(disc.title_sets, clean.title_sets);
    assert_eq!(disc.warnings.len(), 1);
    assert!(
        disc.warnings[0].contains("VTS_01_0.IFO"),
        "{}",
        disc.warnings[0]
    );
    assert!(
        disc.warnings[0].contains("VTS_01_0.BUP"),
        "{}",
        disc.warnings[0]
    );
}

#[test]
fn missing_ifo_falls_back_to_backup() {
    let mut files = fixture_files();
    files.remove("VIDEO_TS.IFO");
    let disc = parse_disc(&MemorySource(files)).expect("backup used");
    assert_eq!(disc.vmg.header.provider_id, "FIXTURE");
    assert!(disc.warnings[0].contains("VIDEO_TS.BUP"));
}

#[test]
fn table_end_past_file_fails_validation_and_uses_backup() {
    let mut files = fixture_files();
    // C_ADT of the title set lives in sector 7; push its end address out of the file.
    let ifo = files.get_mut("VTS_01_0.IFO").unwrap();
    ifo[7 * 2048 + 4..7 * 2048 + 8].copy_from_slice(&0x00FF_FFFFu32.to_be_bytes());
    let disc = parse_disc(&MemorySource(files)).expect("backup used");
    assert!(
        disc.warnings[0].contains("end address"),
        "{}",
        disc.warnings[0]
    );
}

#[test]
fn both_copies_bad_reports_both_errors() {
    let mut files = fixture_files();
    files.get_mut("VIDEO_TS.IFO").unwrap().truncate(100);
    files.get_mut("VIDEO_TS.BUP").unwrap()[0] = b'X';
    let err = parse_disc(&MemorySource(files)).unwrap_err();
    match &err {
        ParseError::BackupAlsoFailed {
            file,
            primary,
            backup_error,
        } => {
            assert_eq!(file, "VIDEO_TS.IFO");
            assert!(primary.to_string().contains("VIDEO_TS.IFO"));
            assert!(backup_error.to_string().contains("VIDEO_TS.BUP"));
        }
        other => panic!("unexpected error {other}"),
    }
}

#[test]
fn errors_name_file_and_offset() {
    let mut files = fixture_files();
    files.remove("VTS_01_0.BUP");
    let ifo = files.get_mut("VTS_01_0.IFO").unwrap();
    // PGCIT search pointer count far larger than the table can hold.
    ifo[2 * 2048..2 * 2048 + 2].copy_from_slice(&0xFFFFu16.to_be_bytes());
    let message = parse_disc(&MemorySource(files)).unwrap_err().to_string();
    assert!(message.contains("VTS_01_0.IFO"), "{message}");
    assert!(message.contains("0x1008"), "{message}");
}

/// Every truncation and a sweep of single-byte corruptions must yield
/// `Ok` or `Err`, never a panic or a huge allocation.
#[test]
fn truncated_and_corrupted_ifos_never_panic() {
    for name in ["VIDEO_TS.IFO", "VTS_01_0.IFO"] {
        let original = fixture_files()[name].clone();
        for len in (0..original.len()).step_by(7) {
            let mut files = fixture_files();
            files.remove(&name.replace(".IFO", ".BUP"));
            files.get_mut(name).unwrap().truncate(len);
            let _ = parse_disc(&MemorySource(files));
        }
        for pos in (0..original.len()).step_by(4) {
            for value in [0x00, 0xFF] {
                let mut files = fixture_files();
                files.remove(&name.replace(".IFO", ".BUP"));
                files.get_mut(name).unwrap()[pos] = value;
                let _ = parse_disc(&MemorySource(files));
            }
        }
    }
}

/// Many search pointers naming one command-heavy PGC must hit the copy
/// budget instead of multiplying the PGC in memory.
#[test]
fn shared_pgc_copies_are_bounded() {
    use common::fixture_disc::{TITLE_CELLS, title_set_ifo};
    use common::ifo_fixture_builder::{PRE_COMMAND, pgc, pgcit};

    let mut heavy = pgc(&[1, 2], &TITLE_CELLS, false);
    let table_at = heavy.len() as u16;
    heavy[0xE4..0xE6].copy_from_slice(&table_at.to_be_bytes());
    let commands = 500u16;
    heavy.extend(commands.to_be_bytes());
    heavy.extend([0, 0, 0, 0]);
    heavy.extend((8 + 8 * u32::from(commands) - 1).to_be_bytes()[2..].to_vec());
    (0..commands).for_each(|_| heavy.extend(PRE_COMMAND));
    let mut table = pgcit(&[(0x81, heavy)]);
    // Add 300 more search pointers aimed at the same PGC (offsets shift by 8 each).
    let extra = 300usize;
    let first_offset = u32::from_be_bytes(table[12..16].try_into().unwrap()) + 8 * extra as u32;
    table[12..16].copy_from_slice(&first_offset.to_be_bytes());
    let pointer: Vec<u8> = [&table[8..12], &first_offset.to_be_bytes()[..]].concat();
    let body = table.split_off(16);
    (0..extra).for_each(|_| table.extend(&pointer));
    table.extend(body);
    table[0..2].copy_from_slice(&(1 + extra as u16).to_be_bytes());
    let last = (table.len() - 1) as u32;
    table[4..8].copy_from_slice(&last.to_be_bytes());

    let mut ifo = title_set_ifo();
    let sector = (ifo.len() / 2048) as u32;
    ifo.extend(&table);
    ifo.resize(ifo.len().div_ceil(2048) * 2048, 0);
    ifo[0xCC..0xD0].copy_from_slice(&sector.to_be_bytes());
    let mut files = fixture_files();
    files.remove("VTS_01_0.BUP");
    files.insert("VTS_01_0.IFO".to_owned(), ifo);
    let err = parse_disc(&MemorySource(files)).unwrap_err().to_string();
    assert!(err.contains("budget"), "{err}");
}
