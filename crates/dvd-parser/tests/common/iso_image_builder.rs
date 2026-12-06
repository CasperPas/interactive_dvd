//! Builds small ISO 9660 images in memory for source tests.
//!
//! Layout: sectors 0..15 system area, 16 primary volume descriptor, 17 set
//! terminator, 18 root directory, 19 `VIDEO_TS` directory, then file data.

use std::collections::BTreeMap;

const SECTOR: usize = 2048;
/// Directory record flags: directory, and "more extents follow".
const DIR: u8 = 0x02;
const MULTI_EXTENT: u8 = 0x80;

/// One directory record (ECMA-119 9.1) with both-endian fields.
fn record(name: &[u8], lba: u32, size: u32, flags: u8) -> Vec<u8> {
    let len = 33 + name.len() + (name.len() + 1) % 2;
    let mut r = vec![0u8; len];
    r[0] = len as u8;
    r[2..6].copy_from_slice(&lba.to_le_bytes());
    r[6..10].copy_from_slice(&lba.to_be_bytes());
    r[10..14].copy_from_slice(&size.to_le_bytes());
    r[14..18].copy_from_slice(&size.to_be_bytes());
    r[25] = flags;
    r[32] = name.len() as u8;
    r[33..33 + name.len()].copy_from_slice(name);
    r
}

fn directory(self_lba: u32, parent_lba: u32, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut d = record(&[0], self_lba, SECTOR as u32, DIR);
    d.extend(record(&[1], parent_lba, SECTOR as u32, DIR));
    entries.iter().for_each(|e| d.extend(e));
    assert!(d.len() <= SECTOR, "fixture directory must fit one sector");
    d.resize(SECTOR, 0);
    d
}

/// An ISO image whose `VIDEO_TS` directory holds `files`, named `NAME;1`.
/// Files named in `split` are stored as a multi-extent file: their first
/// sector, one unrelated filler sector, then the rest in a second extent.
pub fn iso_with_video_ts(files: &BTreeMap<String, Vec<u8>>, split: &[&str]) -> Vec<u8> {
    let mut next_lba = 20u32;
    let mut records = Vec::new();
    let mut data = Vec::new();
    // Appends one extent, optionally followed by a filler sector.
    let mut add_extent = |name: &str, bytes: &[u8], flags: u8, filler: bool| {
        let id = format!("{name};1");
        records.push(record(id.as_bytes(), next_lba, bytes.len() as u32, flags));
        let mut padded = bytes.to_vec();
        padded.resize(bytes.len().div_ceil(SECTOR).max(1) * SECTOR, 0);
        if filler {
            padded.extend([0xEE; SECTOR]);
        }
        next_lba += (padded.len() / SECTOR) as u32;
        data.extend(padded);
    };
    for (name, bytes) in files {
        if split.contains(&name.as_str()) && bytes.len() > SECTOR {
            add_extent(name, &bytes[..SECTOR], MULTI_EXTENT, true);
            add_extent(name, &bytes[SECTOR..], 0, false);
        } else {
            add_extent(name, bytes, 0, false);
        }
    }
    let mut image = vec![0u8; 16 * SECTOR];
    let mut pvd = vec![0u8; SECTOR];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    pvd[128..130].copy_from_slice(&(SECTOR as u16).to_le_bytes());
    pvd[130..132].copy_from_slice(&(SECTOR as u16).to_be_bytes());
    pvd[156..190].copy_from_slice(&record(&[0], 18, SECTOR as u32, DIR));
    image.extend(pvd);
    let mut terminator = vec![0u8; SECTOR];
    terminator[0] = 255;
    terminator[1..6].copy_from_slice(b"CD001");
    image.extend(terminator);
    image.extend(directory(
        18,
        18,
        &[record(b"VIDEO_TS", 19, SECTOR as u32, DIR)],
    ));
    image.extend(directory(19, 18, &records));
    image.extend(data);
    image
}

/// An image carrying only UDF volume recognition descriptors (no CD001).
pub fn udf_only_image() -> Vec<u8> {
    let mut image = vec![0u8; 16 * SECTOR];
    for id in [b"BEA01", b"NSR02", b"TEA01"] {
        let mut s = vec![0u8; SECTOR];
        s[1..6].copy_from_slice(id);
        s[6] = 1;
        image.extend(s);
    }
    image.resize(260 * SECTOR, 0);
    image
}
