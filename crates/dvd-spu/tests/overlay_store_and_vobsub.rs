//! Content-named overlay store with deduplication, the stored zip, and the
//! VobSub `.idx`/`.sub` writer.

mod common;

use std::collections::BTreeSet;

use common::private_pack;
use dvd_spu::{IdxHeader, OverlayStore, StoredZipWriter, VobSubWriter};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("idvd-spu-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn u16le(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
}
fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

#[test]
fn store_deduplicates_and_zip_is_stored() {
    let dir = scratch("store");
    let store = OverlayStore::open(&dir).unwrap();
    let a = store.put(b"\x89PNG image a").unwrap();
    let b = store.put(b"\x89PNG image b").unwrap();
    assert_eq!(
        store.put(b"\x89PNG image a").unwrap(),
        a,
        "identical bytes share a name"
    );
    assert_ne!(a, b);
    assert!(a.ends_with(".png") && a.len() == 20);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);

    let zip_path = dir.join("overlays.zip");
    store
        .write_zip(&BTreeSet::from([a.clone(), b.clone()]), &zip_path)
        .unwrap();
    let zip = std::fs::read(&zip_path).unwrap();
    let eocd = zip.len() - 22;
    assert_eq!(u32le(&zip, eocd), 0x0605_4B50);
    assert_eq!(u16le(&zip, eocd + 10), 2);
    let mut at = u32le(&zip, eocd + 16) as usize;
    let mut names = Vec::new();
    for _ in 0..2 {
        assert_eq!(u32le(&zip, at), 0x0201_4B50);
        assert_eq!(u16le(&zip, at + 10), 0, "method: stored");
        let (crc, size) = (u32le(&zip, at + 16), u32le(&zip, at + 20) as usize);
        let name_len = u16le(&zip, at + 28);
        let local = u32le(&zip, at + 42) as usize;
        let name = String::from_utf8(zip[at + 46..at + 46 + name_len].to_vec()).unwrap();
        let data_at = local + 30 + u16le(&zip, local + 26);
        assert_eq!(crc32fast::hash(&zip[data_at..data_at + size]), crc);
        names.push(name);
        at += 46 + name_len;
    }
    let mut expected = vec![a.clone(), b];
    expected.sort();
    assert_eq!(names, expected, "entries in name order");

    let bad = BTreeSet::from(["../evil.png".to_owned()]);
    assert!(
        store.write_zip(&bad, &dir.join("x.zip")).is_err(),
        "only generated names"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn empty_zip_is_valid() {
    let out = StoredZipWriter::new(Vec::new()).finish().unwrap();
    assert_eq!(out.len(), 22);
}

#[test]
fn vobsub_writer_indexes_unit_starts_and_normalises_the_stream() {
    let mut palette = [[0u8; 3]; 16];
    palette[1] = [0x12, 0x34, 0x56];
    let header = IdxHeader {
        width: 720,
        height: 480,
        palette,
        language: Some("en".to_owned()),
    };
    let mut w = VobSubWriter::new(Vec::new(), Vec::new(), &header, 3, 90_000).unwrap();
    assert!(
        w.write_pack(&private_pack(
            0x23,
            Some(90_000 + 90 * 61_234),
            &[0, 8, 0, 4]
        ))
        .unwrap()
    );
    assert!(
        w.write_pack(&private_pack(0x23, None, &[1, 2, 3, 4]))
            .unwrap()
    );
    assert!(
        !w.write_pack(&private_pack(0x20, Some(5), &[0, 4, 0, 4]))
            .unwrap(),
        "other stream"
    );
    assert!(
        !w.write_pack(&private_pack(0x80, Some(5), &[0; 8])).unwrap(),
        "audio"
    );
    assert!(
        w.write_pack(&private_pack(0x23, Some(10), &[0, 4, 0, 4]))
            .unwrap(),
        "early: clamped"
    );
    assert_eq!(w.entries, 2);
    let (idx, sub) = w.finish().unwrap();
    let idx = String::from_utf8(idx).unwrap();
    let lines: Vec<&str> = idx.lines().collect();
    assert_eq!(
        lines[0],
        "# VobSub index file, v7 (do not modify this line!)"
    );
    assert_eq!(lines[1], "size: 720x480");
    assert!(lines[2].starts_with("palette: 000000, 123456, 000000"));
    assert_eq!(lines[4], "id: en, index: 0");
    assert_eq!(lines[5], "timestamp: 00:01:01:234, filepos: 000000000");
    assert_eq!(lines[6], "timestamp: 00:00:00:000, filepos: 000001000");
    assert_eq!(sub.len(), 3 * 2048);
    assert_eq!(sub[20 + 3 + 5], 0x20, "substream rewritten to stream 0");
    assert_eq!(sub[2048 + 20 + 3], 0x20);
}
