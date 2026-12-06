//! Video, audio and subpicture stream attributes.

use serde::Serialize;

/// Streams of a menu domain: one video, up to 8 audio, at most 1 subpicture.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MenuStreamAttributes {
    pub video: VideoAttributes,
    pub audio: Vec<AudioAttributes>,
    pub subpicture: Option<SubpictureAttributes>,
}

/// Streams of a title domain: one video, up to 8 audio, up to 32 subpictures.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TitleStreamAttributes {
    pub video: VideoAttributes,
    pub audio: Vec<AudioAttributes>,
    pub subpicture: Vec<SubpictureAttributes>,
}

/// One VTS_ATRT entry: a copy of a title set's attributes kept in the VMG.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TitleSetAttributes {
    pub category: u32,
    pub menu_streams: MenuStreamAttributes,
    pub title_streams: TitleStreamAttributes,
}

/// MPEG video coding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCoding {
    Mpeg1,
    Mpeg2,
    Reserved(u8),
}

/// Television standard of the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TvStandard {
    Ntsc,
    Pal,
    Reserved(u8),
}

/// Display aspect ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectRatio {
    FourByThree,
    SixteenByNine,
    Reserved(u8),
}

/// Video attributes (2 bytes on disc).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VideoAttributes {
    pub coding: VideoCoding,
    pub standard: TvStandard,
    pub aspect_ratio: AspectRatio,
    pub auto_pan_scan_disallowed: bool,
    pub auto_letterbox_disallowed: bool,
    pub line21_field1: bool,
    pub line21_field2: bool,
    pub constant_bit_rate: bool,
    pub width: u16,
    pub height: u16,
    pub letterboxed: bool,
    /// Source is film rather than camera (PAL only).
    pub film_source: bool,
}

/// Audio coding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioCoding {
    Ac3,
    Mpeg1,
    Mpeg2Extended,
    Lpcm,
    Dts,
    Reserved(u8),
}

/// Audio attributes (8 bytes on disc).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioAttributes {
    pub coding: AudioCoding,
    pub multichannel_extension: bool,
    /// ISO 639 code, present only when the language type says so.
    pub language: Option<String>,
    /// 0 unspecified, 1 karaoke, 2 surround.
    pub application_mode: u8,
    /// Quantisation / dynamic range bits as stored.
    pub quantization: u8,
    /// 48000 or 96000; `None` for reserved values.
    pub sample_rate_hz: Option<u32>,
    pub channels: u8,
    /// 0 unspecified, 1 normal, 2 visually impaired, 3 and 4 director's comments.
    pub code_extension: u8,
}

/// Subpicture attributes (6 bytes on disc).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubpictureAttributes {
    /// 0 is 2-bit run-length coding.
    pub coding_mode: u8,
    pub language: Option<String>,
    /// 1 normal, 2 large, 3 children, 5 normal captions, ... as stored.
    pub code_extension: u8,
}
