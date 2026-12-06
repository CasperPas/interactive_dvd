//! Assembles the fixture disc: `VIDEO_TS.IFO`, `VTS_01_0.IFO`, their `.BUP`
//! copies and tiny VOB files whose sectors are tagged with their index.

use std::collections::BTreeMap;

use super::ifo_fixture_builder::{
    Image, attributes, cell_address_table, pgc, pgci_ut, pgcit, vobu_map,
};

/// Title cells: (VOB ID, Cell ID, first sector, last sector). The title VOB
/// set has 4 sectors split over two files, so cell 2 spans both.
pub const TITLE_CELLS: [(u16, u8, u32, u32); 2] = [(1, 1, 0, 0), (1, 2, 1, 3)];
pub const MENU_CELLS: [(u16, u8, u32, u32); 1] = [(1, 1, 0, 1)];

/// Builds `VIDEO_TS.IFO`.
pub fn video_manager_ifo() -> Vec<u8> {
    let mut img = Image::sectors(7);
    img.put(0, b"DVDVIDEO-VMG");
    img.u32(0x0C, 20);
    img.u32(0x1C, 6);
    img.u16(0x20, 0x0011);
    img.u16(0x26, 1);
    img.u16(0x28, 1);
    img.u16(0x3E, 1);
    img.put(0x40, b"FIXTURE");
    img.u32(0x80, 0x1FF);
    img.u32(0x84, 0x400);
    img.put(0x400, &pgc(&[], &[], true)); // first-play PGC: commands only
    img.u32(0xC0, 7);
    for (field, sector) in [
        (0xC4, 1),
        (0xC8, 2),
        (0xCC, 3),
        (0xD0, 4),
        (0xD8, 5),
        (0xDC, 6),
    ] {
        img.u32(field, sector);
    }
    attributes(&mut img, 0x100, false);
    // TT_SRPT: one title in VTS 1, two chapters.
    img.put(2048, &[0, 1, 0, 0, 0, 0, 0, 19]);
    img.put(2048 + 8, &[0x3C, 1, 0, 2, 0, 0, 1, 1, 0, 0, 0, 30]);
    let menus = pgci_ut(pgcit(&[(0x82, pgc(&[1], &MENU_CELLS, false))]));
    img.put(2 * 2048, &menus);
    // PTL_MAIT: one country, one title set, masks at offset 16.
    let mut ptl = vec![0, 1, 0, 1, 0, 0, 0, 0, b'U', b'S', 0, 0, 0, 16, 0, 0];
    for level in (1..=8u16).rev() {
        ptl.extend(level.to_be_bytes());
        ptl.extend((level * 0x100).to_be_bytes());
    }
    let last = (ptl.len() - 1) as u32;
    ptl[4..8].copy_from_slice(&last.to_be_bytes());
    img.put(3 * 2048, &ptl);
    // VTS_ATRT: one entry at offset 12; the attribute block starts 8 bytes in.
    let atr = 4 * 2048;
    img.put(atr, &[0, 1, 0, 0]);
    img.u32(atr + 4, 12 + 0x21E - 1);
    img.u32(atr + 8, 12);
    img.u32(atr + 12, 0x21E - 1);
    img.u32(atr + 16, 0);
    attributes(&mut img, atr + 12 + 8, true);
    img.put(5 * 2048, &cell_address_table(&[(1, 1, 0, 1)]));
    img.put(6 * 2048, &vobu_map(&[0]));
    img.0
}

/// Builds `VTS_01_0.IFO`.
pub fn title_set_ifo() -> Vec<u8> {
    let mut img = Image::sectors(9);
    img.put(0, b"DVDVIDEO-VTS");
    img.u32(0x0C, 40);
    img.u32(0x1C, 8);
    img.u16(0x20, 0x0011);
    img.u32(0x80, 0x3FF);
    img.u32(0xC0, 9);
    img.u32(0xC4, 11);
    for (i, field) in (0xC8..=0xE4).step_by(4).enumerate() {
        img.u32(field, i as u32 + 1);
    }
    attributes(&mut img, 0x100, true);
    // PTT_SRPT: one title, list at offset 12: (PGC 1, PG 1), (PGC 1, PG 2).
    img.put(
        2048,
        &[0, 1, 0, 0, 0, 0, 0, 19, 0, 0, 0, 12, 0, 1, 0, 1, 0, 1, 0, 2],
    );
    img.put(
        2 * 2048,
        &pgcit(&[(0x81, pgc(&[1, 2], &TITLE_CELLS, true))]),
    );
    img.put(
        3 * 2048,
        &pgci_ut(pgcit(&[(0x83, pgc(&[1], &MENU_CELLS, false))])),
    );
    // VTS_TMAPT: one map at offset 12, 10-second unit, two entries.
    img.put(
        4 * 2048,
        &[
            0, 1, 0, 0, 0, 0, 0, 23, 0, 0, 0, 12, 10, 0, 0, 2, 0, 0, 0, 0, 0x80, 0, 0, 2,
        ],
    );
    img.put(5 * 2048, &cell_address_table(&MENU_CELLS));
    img.put(6 * 2048, &vobu_map(&[0]));
    img.put(7 * 2048, &cell_address_table(&TITLE_CELLS));
    img.put(8 * 2048, &vobu_map(&[0, 1, 2]));
    img.0
}

/// `sectors` 2048-byte sectors, each filled with `tag + index`.
pub fn tagged_vob(tag: u8, sectors: u8) -> Vec<u8> {
    (0..sectors).flat_map(|i| vec![tag + i; 2048]).collect()
}

/// All files of the fixture disc, keyed by upper-case name.
pub fn fixture_files() -> BTreeMap<String, Vec<u8>> {
    let vmg = video_manager_ifo();
    let vts = title_set_ifo();
    BTreeMap::from([
        ("VIDEO_TS.IFO".to_owned(), vmg.clone()),
        ("VIDEO_TS.BUP".to_owned(), vmg),
        ("VIDEO_TS.VOB".to_owned(), tagged_vob(0x10, 2)),
        ("VTS_01_0.IFO".to_owned(), vts.clone()),
        ("VTS_01_0.BUP".to_owned(), vts),
        ("VTS_01_0.VOB".to_owned(), tagged_vob(0x20, 2)),
        ("VTS_01_1.VOB".to_owned(), tagged_vob(0x30, 2)),
        ("VTS_01_2.VOB".to_owned(), tagged_vob(0x40, 2)),
    ])
}
