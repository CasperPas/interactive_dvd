//! Test helpers: a 2-bit RLE encoder, an SPU unit builder and subpicture
//! packs, written from the public format description.

#![allow(dead_code)]

/// Nibble writer.
#[derive(Default)]
struct Nibbles(Vec<u8>, bool);

impl Nibbles {
    fn push(&mut self, n: u8) {
        if self.1 {
            *self.0.last_mut().unwrap() |= n & 0xF;
        } else {
            self.0.push(n << 4);
        }
        self.1 = !self.1;
    }
    fn code(&mut self, len: usize, code: u8) {
        let v = (len as u16) << 2 | u16::from(code);
        let nibbles = match len {
            0 => 4,
            1..=3 => 1,
            4..=15 => 2,
            16..=63 => 3,
            _ => 4,
        };
        for i in (0..nibbles).rev() {
            self.push((v >> (4 * i)) as u8 & 0xF);
        }
    }
    fn align(&mut self) {
        self.1 = false;
    }
}

/// RLE-encodes `lines` (pixel codes); the last run of each line uses the
/// "fill to end of line" form when `fill_last` is set.
pub fn encode_field(lines: &[Vec<u8>], fill_last: bool) -> Vec<u8> {
    let mut w = Nibbles::default();
    for line in lines {
        let mut runs: Vec<(usize, u8)> = Vec::new();
        for &c in line {
            match runs.last_mut() {
                Some((n, code)) if *code == c && *n < 255 => *n += 1,
                _ => runs.push((1, c)),
            }
        }
        let last = runs.len() - 1;
        for (i, &(n, c)) in runs.iter().enumerate() {
            w.code(if fill_last && i == last { 0 } else { n }, c);
        }
        w.align();
    }
    w.0
}

/// Builds an SPU unit showing `rows` (pixel codes) at (`x`, `y`) with the
/// given colour and contrast nibble fields (pixel code 3 in the top nibble).
pub fn spu_unit(rows: &[Vec<u8>], x: u16, y: u16, colors: u16, contrast: u16) -> Vec<u8> {
    let width = rows[0].len() as u16;
    let height = rows.len() as u16;
    let top: Vec<Vec<u8>> = rows.iter().step_by(2).cloned().collect();
    let bottom: Vec<Vec<u8>> = rows.iter().skip(1).step_by(2).cloned().collect();
    let top = encode_field(&top, true);
    let bottom = encode_field(&bottom, false);
    let mut unit = vec![0, 0, 0, 0];
    let top_at = unit.len() as u16;
    unit.extend(&top);
    let bottom_at = unit.len() as u16;
    unit.extend(&bottom);
    let dcsq = unit.len() as u16;
    let (x2, y2) = (x + width - 1, y + height - 1);
    unit.extend([0, 0]);
    unit.extend(dcsq.to_be_bytes());
    unit.push(0x01);
    unit.push(0x03);
    unit.extend(colors.to_be_bytes());
    unit.push(0x04);
    unit.extend(contrast.to_be_bytes());
    unit.push(0x05);
    unit.extend([
        (x >> 4) as u8,
        ((x & 0xF) << 4) as u8 | (x2 >> 8) as u8,
        x2 as u8,
        (y >> 4) as u8,
        ((y & 0xF) << 4) as u8 | (y2 >> 8) as u8,
        y2 as u8,
    ]);
    unit.push(0x06);
    unit.extend(top_at.to_be_bytes());
    unit.extend(bottom_at.to_be_bytes());
    unit.push(0xFF);
    let size = unit.len() as u16;
    unit[0..2].copy_from_slice(&size.to_be_bytes());
    unit[2..4].copy_from_slice(&dcsq.to_be_bytes());
    unit
}

/// A 2048-byte pack with one private-stream-1 packet (`substream`), an
/// optional PTS, then padding.
pub fn private_pack(substream: u8, pts: Option<u64>, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; 2048];
    p[..4].copy_from_slice(&[0, 0, 1, 0xBA]);
    p[4] = 0x44;
    p[13] = 0xF8;
    let mut body = vec![0x81, if pts.is_some() { 0x80 } else { 0 }, 0];
    if let Some(pts) = pts {
        body[2] = 5;
        body.extend([
            0x21 | ((pts >> 29) & 0x0E) as u8,
            (pts >> 22) as u8,
            ((pts >> 14) & 0xFE) as u8 | 1,
            (pts >> 7) as u8,
            ((pts << 1) & 0xFE) as u8 | 1,
        ]);
    }
    body.push(substream);
    body.extend(payload);
    p[14..18].copy_from_slice(&[0, 0, 1, 0xBD]);
    p[18..20].copy_from_slice(&(body.len() as u16).to_be_bytes());
    p[20..20 + body.len()].copy_from_slice(&body);
    let pad = 20 + body.len();
    p[pad..pad + 4].copy_from_slice(&[0, 0, 1, 0xBE]);
    p[pad + 4..pad + 6].copy_from_slice(&((2048 - pad - 6) as u16).to_be_bytes());
    p[pad + 6..].fill(0xFF);
    p
}
