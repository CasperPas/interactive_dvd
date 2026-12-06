//! Video, audio and subpicture attribute records and their grouped blocks.
//!
//! The same block layout appears in VMGI_MAT (menu part only, at 0x100),
//! VTSI_MAT (menu part at 0x100, title part at 0x200) and in each VTS_ATRT
//! entry (menu part at 8, title part at 0x108). Offsets inside a part:
//! video at +0, audio count at +2, audio records at +4 (8 x 8 bytes),
//! subpicture count at +0x54, subpicture records at +0x56 (6 bytes each).

use super::byte_reader::ByteReader;
use crate::error::Result;
use crate::model::{
    AspectRatio, AudioAttributes, AudioCoding, MenuStreamAttributes, SubpictureAttributes,
    TitleStreamAttributes, TvStandard, VideoAttributes, VideoCoding,
};

const MAX_AUDIO_STREAMS: u16 = 8;
const MAX_TITLE_SUBPICTURES: u16 = 32;
/// Offset of the title part from the start of an attribute block.
pub const TITLE_PART_OFFSET: usize = 0x100;

/// Parses a menu attribute part starting at absolute `base`.
pub fn parse_menu_streams(r: &ByteReader<'_>, base: usize) -> Result<MenuStreamAttributes> {
    let (video, audio, subpicture) = parse_part(r, base, 1)?;
    Ok(MenuStreamAttributes {
        video,
        audio,
        subpicture: subpicture.into_iter().next(),
    })
}

/// Parses a title attribute part starting at absolute `base`.
pub fn parse_title_streams(r: &ByteReader<'_>, base: usize) -> Result<TitleStreamAttributes> {
    let (video, audio, subpicture) = parse_part(r, base, MAX_TITLE_SUBPICTURES)?;
    Ok(TitleStreamAttributes {
        video,
        audio,
        subpicture,
    })
}

type Part = (
    VideoAttributes,
    Vec<AudioAttributes>,
    Vec<SubpictureAttributes>,
);

fn parse_part(r: &ByteReader<'_>, base: usize, max_subpictures: u16) -> Result<Part> {
    let mut c = r.at(base)?;
    let video = parse_video(c.array()?);
    let audio_count = c.u16()?;
    if audio_count > MAX_AUDIO_STREAMS {
        return Err(c.invalid(format!(
            "{audio_count} audio streams (max {MAX_AUDIO_STREAMS})"
        )));
    }
    let mut audio = Vec::with_capacity(usize::from(audio_count));
    for _ in 0..audio_count {
        audio.push(parse_audio(c.array()?));
    }
    let mut c = r.at(base + 0x54)?;
    let subpicture_count = c.u16()?;
    if subpicture_count > max_subpictures {
        return Err(c.invalid(format!(
            "{subpicture_count} subpicture streams (max {max_subpictures})"
        )));
    }
    let mut subpicture = Vec::with_capacity(usize::from(subpicture_count));
    for _ in 0..subpicture_count {
        subpicture.push(parse_subpicture(c.array()?));
    }
    Ok((video, audio, subpicture))
}

/// Decodes the 2-byte video attribute record.
pub fn parse_video(b: [u8; 2]) -> VideoAttributes {
    let standard = match (b[0] >> 4) & 0x03 {
        0 => TvStandard::Ntsc,
        1 => TvStandard::Pal,
        other => TvStandard::Reserved(other),
    };
    let full_height = if standard == TvStandard::Pal {
        576
    } else {
        480
    };
    let (width, height) = match (b[1] >> 2) & 0x03 {
        0 => (720, full_height),
        1 => (704, full_height),
        2 => (352, full_height),
        _ => (352, full_height / 2),
    };
    VideoAttributes {
        coding: match b[0] >> 6 {
            0 => VideoCoding::Mpeg1,
            1 => VideoCoding::Mpeg2,
            other => VideoCoding::Reserved(other),
        },
        standard,
        aspect_ratio: match (b[0] >> 2) & 0x03 {
            0 => AspectRatio::FourByThree,
            3 => AspectRatio::SixteenByNine,
            other => AspectRatio::Reserved(other),
        },
        auto_pan_scan_disallowed: b[0] & 0x02 != 0,
        auto_letterbox_disallowed: b[0] & 0x01 != 0,
        line21_field1: b[1] & 0x80 != 0,
        line21_field2: b[1] & 0x40 != 0,
        constant_bit_rate: b[1] & 0x10 != 0,
        width,
        height,
        letterboxed: b[1] & 0x02 != 0,
        film_source: b[1] & 0x01 != 0,
    }
}

/// Decodes the 8-byte audio attribute record.
pub fn parse_audio(b: [u8; 8]) -> AudioAttributes {
    let has_language = (b[0] >> 2) & 0x03 == 1;
    AudioAttributes {
        coding: match b[0] >> 5 {
            0 => AudioCoding::Ac3,
            2 => AudioCoding::Mpeg1,
            3 => AudioCoding::Mpeg2Extended,
            4 => AudioCoding::Lpcm,
            6 => AudioCoding::Dts,
            other => AudioCoding::Reserved(other),
        },
        multichannel_extension: b[0] & 0x10 != 0,
        language: has_language.then(|| language_code([b[2], b[3]])).flatten(),
        application_mode: b[0] & 0x03,
        quantization: b[1] >> 6,
        sample_rate_hz: match (b[1] >> 4) & 0x03 {
            0 => Some(48_000),
            1 => Some(96_000),
            _ => None,
        },
        channels: (b[1] & 0x07) + 1,
        code_extension: b[5],
    }
}

/// Decodes the 6-byte subpicture attribute record.
pub fn parse_subpicture(b: [u8; 6]) -> SubpictureAttributes {
    let has_language = b[0] & 0x03 == 1;
    SubpictureAttributes {
        coding_mode: b[0] >> 5,
        language: has_language.then(|| language_code([b[2], b[3]])).flatten(),
        code_extension: b[5],
    }
}

/// Two printable ASCII letters as a language code, else `None`.
pub fn language_code(raw: [u8; 2]) -> Option<String> {
    raw.iter()
        .all(|b| b.is_ascii_alphanumeric())
        .then(|| raw.iter().map(|&b| char::from(b)).collect())
}

/// Lossy two-character code, used where a code is always stored.
pub fn raw_code(raw: [u8; 2]) -> String {
    raw.iter()
        .map(|&b| {
            if b.is_ascii_graphic() {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_pal_widescreen_video() {
        let v = parse_video([0b0101_1100, 0b0000_0001]);
        assert_eq!(v.coding, VideoCoding::Mpeg2);
        assert_eq!(v.standard, TvStandard::Pal);
        assert_eq!(v.aspect_ratio, AspectRatio::SixteenByNine);
        assert_eq!((v.width, v.height), (720, 576));
        assert!(v.film_source);
    }

    #[test]
    fn decodes_ac3_english_six_channels() {
        let a = parse_audio([0b0000_0100, 0b0000_0101, b'e', b'n', 0, 1, 0, 0]);
        assert_eq!(a.coding, AudioCoding::Ac3);
        assert_eq!(a.language.as_deref(), Some("en"));
        assert_eq!(a.channels, 6);
        assert_eq!(a.sample_rate_hz, Some(48_000));
        assert_eq!(a.code_extension, 1);
    }

    #[test]
    fn language_ignored_without_type_flag() {
        let s = parse_subpicture([0, 0, b'd', b'e', 0, 1]);
        assert_eq!(s.language, None);
        let s = parse_subpicture([1, 0, b'd', b'e', 0, 1]);
        assert_eq!(s.language.as_deref(), Some("de"));
    }
}
