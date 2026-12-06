//! DVD playback time: four BCD bytes `hh mm ss ff`.
//!
//! The two top bits of the frame byte carry the frame rate (`01` = 25 fps,
//! `11` = 29.97 fps); the remaining six bits are the BCD frame count.
//! Decoding never fails: a nibble above 9 marks the value as not valid BCD,
//! so one bad time stamp does not reject a whole disc.

use serde::Serialize;

/// Frame rate encoded in a playback time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameRate {
    /// `01`: 25 frames per second (PAL).
    Fps25,
    /// `11`: 30000/1001 frames per second (NTSC).
    Fps29_97,
    /// `00` or `10`: not a defined rate (common on zero durations).
    Unspecified,
}

/// A decoded DVD playback time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BcdTime {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
    pub frame_rate: FrameRate,
    /// False when any nibble was above 9; the fields above are then unreliable.
    pub valid_bcd: bool,
}

impl BcdTime {
    /// Decodes the four on-disc bytes.
    pub fn from_bytes(raw: [u8; 4]) -> Self {
        let frame_rate = match raw[3] >> 6 {
            0b01 => FrameRate::Fps25,
            0b11 => FrameRate::Fps29_97,
            _ => FrameRate::Unspecified,
        };
        let (hours, h_ok) = decode_bcd(raw[0]);
        let (minutes, m_ok) = decode_bcd(raw[1]);
        let (seconds, s_ok) = decode_bcd(raw[2]);
        let (frames, f_ok) = decode_bcd(raw[3] & 0x3f);
        Self {
            hours,
            minutes,
            seconds,
            frames,
            frame_rate,
            valid_bcd: h_ok && m_ok && s_ok && f_ok,
        }
    }

    /// Duration in milliseconds. Frames are converted with the encoded rate;
    /// an unspecified rate contributes no frame time.
    pub fn as_millis(&self) -> u64 {
        let whole = u64::from(self.hours) * 3_600_000
            + u64::from(self.minutes) * 60_000
            + u64::from(self.seconds) * 1_000;
        let frames = u64::from(self.frames);
        let frame_ms = match self.frame_rate {
            FrameRate::Fps25 => frames * 1_000 / 25,
            FrameRate::Fps29_97 => frames * 1_001 / 30,
            FrameRate::Unspecified => 0,
        };
        whole + frame_ms
    }
}

impl std::fmt::Display for BcdTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:02}:{:02}:{:02}.{:02}",
            self.hours, self.minutes, self.seconds, self.frames
        )
    }
}

/// Returns the decimal value of a BCD byte and whether both nibbles were digits.
fn decode_bcd(byte: u8) -> (u8, bool) {
    let hi = byte >> 4;
    let lo = byte & 0x0f;
    (hi * 10 + lo, hi <= 9 && lo <= 9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_ntsc_time() {
        let t = BcdTime::from_bytes([0x01, 0x23, 0x45, 0xc0 | 0x29]);
        assert_eq!((t.hours, t.minutes, t.seconds, t.frames), (1, 23, 45, 29));
        assert_eq!(t.frame_rate, FrameRate::Fps29_97);
        assert!(t.valid_bcd);
        assert_eq!(t.as_millis(), 5_025_000 + 29 * 1001 / 30);
        assert_eq!(t.to_string(), "01:23:45.29");
    }

    #[test]
    fn decodes_pal_time() {
        let t = BcdTime::from_bytes([0x00, 0x00, 0x02, 0x40 | 0x12]);
        assert_eq!(t.frame_rate, FrameRate::Fps25);
        assert_eq!(t.frames, 12);
        assert_eq!(t.as_millis(), 2_000 + 480);
    }

    #[test]
    fn zero_time_has_unspecified_rate() {
        let t = BcdTime::from_bytes([0; 4]);
        assert_eq!(t.frame_rate, FrameRate::Unspecified);
        assert_eq!(t.as_millis(), 0);
        assert!(t.valid_bcd);
    }

    #[test]
    fn invalid_nibbles_are_flagged_not_rejected() {
        let t = BcdTime::from_bytes([0xff, 0x0a, 0x00, 0x40]);
        assert!(!t.valid_bcd);
        assert_eq!(t.hours, 165);
    }
}
