//! 2-bit run-length decoding of subpicture pixel data.
//!
//! Each field (top: even lines, bottom: odd lines) is a nibble stream of
//! codes `run << 2 | pixel code`, written in 1 to 4 nibbles; a run of 0 in
//! the 4-nibble form fills to the end of the line, and every line ends on a
//! byte boundary. Output is clamped: only `keep_width` x `keep_height`
//! pixels are stored, and data running out leaves the rest transparent
//! (code 0) instead of failing.

/// Reads nibbles from a byte slice.
struct NibbleReader<'a> {
    data: &'a [u8],
    /// Position in nibbles.
    pos: usize,
}

impl NibbleReader<'_> {
    fn nibble(&mut self) -> Option<u16> {
        let byte = *self.data.get(self.pos / 2)?;
        let v = if self.pos.is_multiple_of(2) {
            byte >> 4
        } else {
            byte & 0xF
        };
        self.pos += 1;
        Some(u16::from(v))
    }

    /// One run: (length, pixel code); length 0 means "to end of line".
    fn run(&mut self) -> Option<(usize, u8)> {
        let mut v = self.nibble()?;
        for threshold in [0x4, 0x10, 0x40] {
            if v >= threshold {
                break;
            }
            v = v << 4 | self.nibble()?;
        }
        Some((usize::from(v >> 2), (v & 3) as u8))
    }

    fn align(&mut self) {
        self.pos += self.pos % 2;
    }
}

/// Decodes the two fields of `unit` into pixel codes, row-major,
/// `keep_width` x `keep_height`. Lines are `line_width` pixels wide in the
/// stream; columns and lines beyond the kept size are decoded and dropped.
pub fn decode_fields(
    unit: &[u8],
    field_offsets: [u16; 2],
    line_width: usize,
    line_count: usize,
    keep_width: usize,
    keep_height: usize,
) -> Vec<u8> {
    let mut codes = vec![0u8; keep_width * keep_height];
    let mut readers = field_offsets.map(|o| NibbleReader {
        data: unit,
        pos: usize::from(o) * 2,
    });
    let mut exhausted = [false; 2];
    for y in 0..line_count.min(keep_height) {
        let field = y % 2;
        if exhausted[field] {
            continue;
        }
        let reader = &mut readers[field];
        let mut x = 0;
        while x < line_width {
            let Some((len, code)) = reader.run() else {
                exhausted[field] = true;
                break;
            };
            let len = if len == 0 { line_width - x } else { len };
            let end = (x + len).min(line_width);
            if code != 0 && x < keep_width {
                let row = y * keep_width;
                codes[row + x..row + end.min(keep_width)].fill(code);
            }
            x = end;
        }
        reader.align();
    }
    codes
}
