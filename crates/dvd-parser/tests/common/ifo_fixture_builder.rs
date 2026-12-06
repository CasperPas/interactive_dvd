//! Hand-built IFO files for tests: a one-title disc with one title set.
//!
//! Every byte is written here from the public layout notes; no disc data is
//! copied. Tables sit one per sector so offsets are easy to follow.

/// A growable byte image with big-endian writers.
pub struct Image(pub Vec<u8>);

impl Image {
    pub fn sectors(count: usize) -> Self {
        Image(vec![0; count * 2048])
    }
    pub fn put(&mut self, at: usize, bytes: &[u8]) {
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
    }
    pub fn u16(&mut self, at: usize, v: u16) {
        self.put(at, &v.to_be_bytes());
    }
    pub fn u32(&mut self, at: usize, v: u32) {
        self.put(at, &v.to_be_bytes());
    }
}

/// Raw commands used in the fixture PGCs.
pub const PRE_COMMAND: [u8; 8] = [0x71, 0, 0, 0x05, 0x20, 0, 0, 0];
pub const POST_COMMAND: [u8; 8] = [0x30, 0x02, 0, 0, 0, 0x01, 0, 0];
pub const CELL_COMMAND: [u8; 8] = [0x20, 0x04, 0, 0, 0, 0, 0, 0x02];

/// Builds a PGC: `programs` is the program map, `cells` are
/// (VOB ID, Cell ID, first sector, last sector), commands are one of each.
pub fn pgc(programs: &[u8], cells: &[(u16, u8, u32, u32)], with_commands: bool) -> Vec<u8> {
    let mut p = Image(vec![0; 0xEC]);
    p.0[2] = programs.len() as u8;
    p.0[3] = cells.len() as u8;
    p.put(4, &[0x00, 0x01, 0x30, 0xC0 | 0x15]); // 00:01:30.15 at 29.97
    p.u32(8, 0x0000_0001);
    p.u16(0x0C, 0x8000); // audio 0 -> stream 0
    p.put(0x1C, &[0x80, 0x01, 0x02, 0x03]); // subpicture 0
    p.u16(0x9C, 0); // next
    p.u16(0x9E, 0); // prev
    p.u16(0xA0, 1); // goup
    p.0[0xA2] = 5; // still time
    p.0[0xA3] = 0x83; // shuffle, 4 programs
    for i in 0..16u8 {
        p.put(0xA4 + usize::from(i) * 4, &[0, 0x10 + i, 0x80, 0x80]);
    }
    let mut tail = Vec::new();
    if with_commands {
        p.u16(0xE4, 0xEC);
        tail.extend([0, 1, 0, 1, 0, 1, 0, 31]);
        tail.extend(PRE_COMMAND);
        tail.extend(POST_COMMAND);
        tail.extend(CELL_COMMAND);
    }
    p.u16(0xE6, (0xEC + tail.len()) as u16);
    tail.extend(programs);
    if tail.len() % 2 == 1 {
        tail.push(0);
    }
    p.u16(0xE8, (0xEC + tail.len()) as u16);
    for (i, &(_, _, first, last)) in cells.iter().enumerate() {
        let mut c = [0u8; 24];
        c[0] = if i == 0 { 0x08 } else { 0x02 }; // seamless / STC discontinuity
        c[2] = 0; // still
        c[3] = if with_commands { 1 } else { 0 };
        c[4..8].copy_from_slice(&[0, 0, 0x45, 0xC0]);
        c[8..12].copy_from_slice(&first.to_be_bytes());
        c[16..20].copy_from_slice(&last.to_be_bytes());
        c[20..24].copy_from_slice(&last.to_be_bytes());
        tail.extend(c);
    }
    p.u16(0xEA, (0xEC + tail.len()) as u16);
    for &(vob, cell, _, _) in cells {
        tail.extend(vob.to_be_bytes());
        tail.extend([0, cell]);
    }
    p.0.extend(tail);
    p.0
}

/// PGCIT (or one language unit) holding `pgcs` with the given entry bytes.
pub fn pgcit(pgcs: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0u8; 8 + 8 * pgcs.len()];
    out[0..2].copy_from_slice(&(pgcs.len() as u16).to_be_bytes());
    for (i, (entry, body)) in pgcs.iter().enumerate() {
        let offset = out.len() as u32;
        out[8 + i * 8] = *entry;
        out[8 + i * 8 + 4..8 + i * 8 + 8].copy_from_slice(&offset.to_be_bytes());
        out.extend(body);
    }
    let last = (out.len() - 1) as u32;
    out[4..8].copy_from_slice(&last.to_be_bytes());
    out
}

/// PGCI_UT with a single English language unit.
pub fn pgci_ut(unit: Vec<u8>) -> Vec<u8> {
    let mut out = vec![0, 1, 0, 0, 0, 0, 0, 0, b'e', b'n', 0, 0x80, 0, 0, 0, 16];
    out.extend(unit);
    let last = (out.len() - 1) as u32;
    out[4..8].copy_from_slice(&last.to_be_bytes());
    out
}

/// C_ADT with the given (VOB ID, Cell ID, first, last) entries.
pub fn cell_address_table(cells: &[(u16, u8, u32, u32)]) -> Vec<u8> {
    let mut out = vec![0, 1, 0, 0];
    out.extend(((8 + 12 * cells.len() - 1) as u32).to_be_bytes());
    for &(vob, cell, first, last) in cells {
        out.extend(vob.to_be_bytes());
        out.extend([cell, 0]);
        out.extend(first.to_be_bytes());
        out.extend(last.to_be_bytes());
    }
    out
}

/// VOBU_ADMAP with the given start sectors.
pub fn vobu_map(sectors: &[u32]) -> Vec<u8> {
    let mut out = ((4 + 4 * sectors.len() - 1) as u32).to_be_bytes().to_vec();
    sectors.iter().for_each(|s| out.extend(s.to_be_bytes()));
    out
}

/// Writes the attribute block shared by VMGI/VTSI/VTS_ATR at `base`.
pub fn attributes(img: &mut Image, base: usize, with_title_part: bool) {
    img.put(base, &[0x4C, 0x00]); // MPEG-2 NTSC 16:9 720x480
    img.u16(base + 0x54, 1);
    img.put(base + 0x56, &[0x01, 0, b'e', b'n', 0, 1]);
    if with_title_part {
        let t = base + 0x100;
        img.put(t, &[0x4C, 0x00]);
        img.u16(t + 2, 1);
        img.put(t + 4, &[0x04, 0x01, b'e', b'n', 0, 1, 0, 0]); // AC3 English 2 ch
        img.u16(t + 0x54, 1);
        img.put(t + 0x56, &[0x01, 0, b'f', b'r', 0, 1]);
    }
}
