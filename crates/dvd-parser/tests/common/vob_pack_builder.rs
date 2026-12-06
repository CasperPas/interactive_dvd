//! Hand-built 2048-byte packs for VOB tests: NAV packs with chosen PCI and
//! DSI fields, video filler packs and subpicture packs. Every byte is
//! written from the public pack layout; no disc data is copied.

/// Highlight information of a NAV pack.
#[derive(Debug, Clone)]
pub struct HliSpec {
    pub status: u16,
    pub start_ptm: u32,
    pub end_ptm: u32,
    /// (x0, y0, x1, y1, colour group); nav links and command are derived
    /// from the index so specs stay short.
    pub buttons: Vec<(u16, u16, u16, u16, u8)>,
    /// Last byte of every button command (lets tests change commands only).
    pub command_tag: u8,
    pub forced_select: u8,
    /// Selection / action colour words of colour group 1.
    pub group1_colors: [u32; 2],
}

impl HliSpec {
    pub fn new(status: u16, start_ptm: u32, end_ptm: u32) -> Self {
        Self {
            status,
            start_ptm,
            end_ptm,
            buttons: vec![(100, 200, 140, 220, 1), (100, 240, 140, 260, 1)],
            command_tag: 1,
            forced_select: 0,
            group1_colors: [0x3210_FFF0, 0x7654_FFF0],
        }
    }
}

/// Fields of a NAV pack.
#[derive(Debug, Clone)]
pub struct NavSpec {
    pub sector: u32,
    pub vobu_start_ptm: u32,
    pub vobu_end_ptm: u32,
    pub vob_id: u16,
    pub cell_id: u8,
    pub hli: Option<HliSpec>,
}

fn pack_header(p: &mut [u8]) {
    p[..4].copy_from_slice(&[0, 0, 1, 0xBA]);
    p[4] = 0x44;
    p[13] = 0xF8; // no stuffing
}

/// A NAV pack: pack header, system header, PCI and DSI.
pub fn nav_pack(spec: &NavSpec) -> Vec<u8> {
    let mut p = vec![0u8; 2048];
    pack_header(&mut p);
    p[14..20].copy_from_slice(&[0, 0, 1, 0xBB, 0x00, 0x12]);
    p[0x26..0x2C].copy_from_slice(&[0, 0, 1, 0xBF, 0x03, 0xD4]);
    p[0x2C] = 0x00;
    let pci = 0x2D;
    p[pci..pci + 4].copy_from_slice(&spec.sector.to_be_bytes());
    p[pci + 0x0C..pci + 0x10].copy_from_slice(&spec.vobu_start_ptm.to_be_bytes());
    p[pci + 0x10..pci + 0x14].copy_from_slice(&spec.vobu_end_ptm.to_be_bytes());
    if let Some(h) = &spec.hli {
        write_hli(&mut p[pci..pci + 979], h);
    }
    p[0x400..0x406].copy_from_slice(&[0, 0, 1, 0xBF, 0x03, 0xFA]);
    p[0x406] = 0x01;
    let dsi = 0x407;
    p[dsi + 4..dsi + 8].copy_from_slice(&spec.sector.to_be_bytes());
    p[dsi + 0x18..dsi + 0x1A].copy_from_slice(&spec.vob_id.to_be_bytes());
    p[dsi + 0x1B] = spec.cell_id;
    p
}

fn write_hli(d: &mut [u8], h: &HliSpec) {
    d[0x60..0x62].copy_from_slice(&h.status.to_be_bytes());
    d[0x62..0x66].copy_from_slice(&h.start_ptm.to_be_bytes());
    d[0x66..0x6A].copy_from_slice(&h.end_ptm.to_be_bytes());
    d[0x6E..0x70].copy_from_slice(&0x1400u16.to_be_bytes()); // one group, display type normal
    d[0x71] = h.buttons.len() as u8;
    d[0x74] = h.forced_select;
    d[0x76..0x7A].copy_from_slice(&h.group1_colors[0].to_be_bytes());
    d[0x7A..0x7E].copy_from_slice(&h.group1_colors[1].to_be_bytes());
    for (i, &(x0, y0, x1, y1, group)) in h.buttons.iter().enumerate() {
        let b = 0x8E + i * 18;
        d[b] = group << 6 | (x0 >> 4) as u8;
        d[b + 1] = ((x0 & 0x0F) << 4) as u8 | (x1 >> 8) as u8;
        d[b + 2] = (x1 & 0xFF) as u8;
        d[b + 3] = (y0 >> 4) as u8;
        d[b + 4] = ((y0 & 0x0F) << 4) as u8 | (y1 >> 8) as u8;
        d[b + 5] = (y1 & 0xFF) as u8;
        d[b + 6] = i as u8 + 1;
        d[b + 10..b + 18].copy_from_slice(&[0x30, 0x02, 0, 0, 0, 0x01, 0, h.command_tag]);
    }
}

/// Encodes a 33-bit PTS in the 5-byte PES layout.
pub fn pts_bytes(pts: u64) -> [u8; 5] {
    [
        0x21 | ((pts >> 29) & 0x0E) as u8,
        (pts >> 22) as u8,
        ((pts >> 14) & 0xFE) as u8 | 1,
        (pts >> 7) as u8,
        ((pts << 1) & 0xFE) as u8 | 1,
    ]
}

/// A pack holding one PES packet of `stream_id` (private stream 1 gets
/// `substream`), then a padding packet filling the pack.
pub fn pes_pack(stream_id: u8, substream: Option<u8>, pts: Option<u64>, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; 2048];
    pack_header(&mut p);
    let mut body = vec![0x81, if pts.is_some() { 0x80 } else { 0 }, 0];
    if let Some(pts) = pts {
        body[2] = 5;
        body.extend(pts_bytes(pts));
    }
    body.extend(substream);
    body.extend(payload);
    let at = 14;
    p[at..at + 3].copy_from_slice(&[0, 0, 1]);
    p[at + 3] = stream_id;
    p[at + 4..at + 6].copy_from_slice(&(body.len() as u16).to_be_bytes());
    p[at + 6..at + 6 + body.len()].copy_from_slice(&body);
    let pad = at + 6 + body.len();
    let rest = 2048 - pad - 6;
    p[pad..pad + 4].copy_from_slice(&[0, 0, 1, 0xBE]);
    p[pad + 4..pad + 6].copy_from_slice(&(rest as u16).to_be_bytes());
    p[pad + 6..].fill(0xFF);
    p
}

/// A video pack with filler payload `tag`.
pub fn video_pack(tag: u8) -> Vec<u8> {
    pes_pack(0xE0, None, None, &[tag; 64])
}

/// A subpicture pack of physical stream `stream`.
pub fn spu_pack(stream: u8, pts: Option<u64>, payload: &[u8]) -> Vec<u8> {
    pes_pack(0xBD, Some(0x20 + stream), pts, payload)
}
