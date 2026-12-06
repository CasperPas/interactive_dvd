//! Control part of a subpicture unit (SPU): display area, colours,
//! contrast, RLE field offsets and display start/stop.
//!
//! Layout: unit size (2 bytes), offset of the control sequence table (2),
//! RLE pixel data, then display control sequences (DCSQ). Each DCSQ is a
//! delay (2 bytes, units of 1024/90000 s), the offset of the next DCSQ (2)
//! and commands up to 0xFF. All offsets are untrusted and checked.

use crate::error::SpuError;

/// Delay unit of a control sequence, in 90 kHz ticks.
pub const DELAY_TICKS: u64 = 1024;
/// Guard against looping sequence chains.
const MAX_SEQUENCES: usize = 64;

/// Inclusive pixel rectangle of the subpicture on the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayArea {
    pub x1: u16,
    pub y1: u16,
    pub x2: u16,
    pub y2: u16,
}

/// Decoded control information of one SPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuControl {
    pub area: DisplayArea,
    /// Palette index for pixel codes 0 (background) .. 3 (emphasis 2).
    pub colors: [u8; 4],
    /// Contrast 0 (transparent) .. 15 (opaque) for pixel codes 0..3.
    pub contrast: [u8; 4],
    /// Byte offsets of the top and bottom field RLE data within the unit.
    pub field_offsets: [u16; 2],
    /// Delay of the start command, in [`DELAY_TICKS`] units.
    pub start_delay: Option<u16>,
    pub stop_delay: Option<u16>,
    /// Started with the forced-display command.
    pub forced: bool,
}

fn be16(d: &[u8], at: usize) -> Result<u16, SpuError> {
    d.get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or(SpuError::Truncated(at))
}

/// Splits a 2-byte nibble field into four values, pixel code 0 first.
fn nibbles(v: u16) -> [u8; 4] {
    [0, 1, 2, 3].map(|c| ((v >> (4 * c)) & 0xF) as u8)
}

/// Parses the control sequences of `unit`. Attributes set after the
/// sequence that starts the display are ignored (the image as first shown).
pub fn parse_control(unit: &[u8]) -> Result<SpuControl, SpuError> {
    let size = usize::from(be16(unit, 0)?);
    let unit = unit.get(..size).ok_or(SpuError::Truncated(size))?;
    let mut at = usize::from(be16(unit, 2)?);
    let (mut area, mut offsets) = (None, None);
    let (mut colors, mut contrast) = ([0u8; 4], [0u8; 4]);
    let (mut start_delay, mut stop_delay, mut forced) = (None, None, false);
    for _ in 0..MAX_SEQUENCES {
        let delay = be16(unit, at)?;
        let next = usize::from(be16(unit, at + 2)?);
        let shown_before = start_delay.is_some();
        let mut pos = at + 4;
        loop {
            let cmd = *unit.get(pos).ok_or(SpuError::Truncated(pos))?;
            pos += 1;
            let arg = |len: usize| unit.get(pos..pos + len).ok_or(SpuError::Truncated(pos));
            match cmd {
                0x00 | 0x01 => {
                    forced |= cmd == 0x00 && start_delay.is_none();
                    start_delay.get_or_insert(delay);
                }
                0x02 => {
                    stop_delay.get_or_insert(delay);
                }
                0x03 | 0x04 => {
                    let v = nibbles(u16::from_be_bytes(arg(2)?.try_into().unwrap_or([0; 2])));
                    if !shown_before {
                        *if cmd == 0x03 {
                            &mut colors
                        } else {
                            &mut contrast
                        } = v;
                    }
                    pos += 2;
                }
                0x05 => {
                    let b = arg(6)?;
                    let a = DisplayArea {
                        x1: u16::from(b[0]) << 4 | u16::from(b[1]) >> 4,
                        x2: (u16::from(b[1]) & 0xF) << 8 | u16::from(b[2]),
                        y1: u16::from(b[3]) << 4 | u16::from(b[4]) >> 4,
                        y2: (u16::from(b[4]) & 0xF) << 8 | u16::from(b[5]),
                    };
                    if !shown_before {
                        area = Some(a);
                    }
                    pos += 6;
                }
                0x06 => {
                    let b = arg(4)?;
                    if !shown_before {
                        offsets = Some([
                            u16::from_be_bytes([b[0], b[1]]),
                            u16::from_be_bytes([b[2], b[3]]),
                        ]);
                    }
                    pos += 4;
                }
                0x07 => pos += usize::from(be16(unit, pos)?).max(2),
                _ => break, // 0xFF ends the sequence; unknown commands too
            }
        }
        if next <= at {
            break; // the last sequence points at itself
        }
        at = next;
    }
    Ok(SpuControl {
        area: area.ok_or(SpuError::Missing("display area"))?,
        colors,
        contrast,
        field_offsets: offsets.ok_or(SpuError::Missing("field offsets"))?,
        start_delay,
        stop_delay,
        forced,
    })
}
