//! Encoder settings and the named presets.
//!
//! Video: one of the encoders in the [`encoder_catalog`](crate::encoder_catalog)
//! table (AV1, HEVC, H.264, VP9 or FFV1; software or hardware), with a quality
//! value (CRF or the encoder's constant-quality equivalent) and a speed preset.
//! Audio: AC3, DTS and MPEG audio are copied by default, LPCM becomes FLAC;
//! either can be re-encoded to Opus or AAC instead.

use std::collections::BTreeMap;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::encoder_catalog::{Format, spec};

/// Video encoder. The serialized names are the table's `name` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VideoCodec {
    SvtAv1,
    Av1Nvenc,
    Av1Qsv,
    Av1Amf,
    Av1Vaapi,
    Av1Mf,
    X265,
    HevcNvenc,
    HevcQsv,
    HevcAmf,
    HevcVaapi,
    HevcMf,
    HevcVideotoolbox,
    H264Nvenc,
    H264Qsv,
    H264Amf,
    H264Vaapi,
    H264Mf,
    H264Videotoolbox,
    X264,
    Vp9Qsv,
    Vp9Vaapi,
    Vp9,
    Ffv1,
}

impl VideoCodec {
    pub const ALL: [VideoCodec; 24] = [
        Self::SvtAv1,
        Self::Av1Nvenc,
        Self::Av1Qsv,
        Self::Av1Amf,
        Self::Av1Vaapi,
        Self::Av1Mf,
        Self::X265,
        Self::HevcNvenc,
        Self::HevcQsv,
        Self::HevcAmf,
        Self::HevcVaapi,
        Self::HevcMf,
        Self::HevcVideotoolbox,
        Self::H264Nvenc,
        Self::H264Qsv,
        Self::H264Amf,
        Self::H264Vaapi,
        Self::H264Mf,
        Self::H264Videotoolbox,
        Self::X264,
        Self::Vp9Qsv,
        Self::Vp9Vaapi,
        Self::Vp9,
        Self::Ffv1,
    ];

    /// Table row of this encoder.
    pub fn spec(self) -> &'static crate::encoder_catalog::EncoderSpec {
        spec(self)
    }

    /// ffmpeg encoder name.
    pub fn encoder(self) -> &'static str {
        self.spec().ffmpeg
    }

    /// Name used on the command line (`svt-av1`, `hevc-nvenc`, ...).
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    pub fn is_av1(self) -> bool {
        self.spec().format == Format::Av1
    }

    pub fn is_hardware(self) -> bool {
        self.spec().is_hardware()
    }

    /// The software encoder named in errors when a hardware encoder is
    /// missing. Only SVT-AV1 is bundled, so it is the fallback for every format.
    pub fn software_fallback(self) -> Self {
        Self::SvtAv1
    }

    /// Default speed preset of the encoder.
    pub fn default_preset(self) -> &'static str {
        self.spec().default_preset
    }

    /// Speed presets the encoder accepts, fastest first (empty when it has none).
    pub fn speed_presets(self) -> &'static [&'static str] {
        self.spec().speed_presets
    }
}

impl FromStr for VideoCodec {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|c| c.name() == s || c.encoder() == s)
            .ok_or_else(|| format!("unknown video codec {s:?}"))
    }
}

/// Deinterlacing before encode (one output frame per input frame, only
/// frames flagged interlaced are touched).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Deinterlace {
    Off,
    Yadif,
    Bwdif,
}

impl FromStr for Deinterlace {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "off" => Ok(Self::Off),
            "yadif" => Ok(Self::Yadif),
            "bwdif" => Ok(Self::Bwdif),
            _ => Err(format!(
                "unknown deinterlace mode {s:?} (off, yadif, bwdif)"
            )),
        }
    }
}

/// Video settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoSettings {
    pub codec: VideoCodec,
    /// CRF (software) or constant-quality value (hardware); lower is better.
    pub quality: u8,
    /// Encoder speed preset (`0`..`13` for SVT-AV1, `slow`/`medium`/... for
    /// x265, `p1`..`p7` for NVENC; empty when the encoder has none).
    pub preset: String,
    /// 10-bit output.
    pub ten_bit: bool,
    pub deinterlace: Deinterlace,
    /// Scale to 1080 lines with square pixels.
    pub upscale: bool,
    /// Advanced options of this encoder, by option id (see
    /// [`encoder_option_table`](crate::encoder_option_table)); extra ffmpeg
    /// options are keyed `ffmpeg:<name>`. Empty means the encoder's defaults,
    /// so settings without it serialize and fingerprint as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub advanced: BTreeMap<String, String>,
}

/// What an audio stream becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioCodec {
    Copy,
    Flac,
    Opus,
    Aac,
}

impl FromStr for AudioCodec {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "copy" => Ok(Self::Copy),
            "flac" => Ok(Self::Flac),
            "opus" => Ok(Self::Opus),
            "aac" => Ok(Self::Aac),
            _ => Err(format!("unknown audio codec {s:?} (copy, flac, opus, aac)")),
        }
    }
}

/// Audio settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioSettings {
    /// AC3, DTS and MPEG audio: `Copy`, `Opus` or `Aac`.
    pub compressed: AudioCodec,
    /// LPCM: `Flac`, `Opus` or `Aac` (Matroska has no DVD LPCM).
    pub lpcm: AudioCodec,
    /// Bitrate of Opus/AAC re-encodes, kbit/s.
    pub bitrate_kbps: u32,
    /// Per-track overrides of `compressed`/`lpcm`, keyed by track tag
    /// (`vts1t/audio/0`, see [`crate::matroska_mux::track_tag`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub track_codecs: BTreeMap<String, AudioCodec>,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            compressed: AudioCodec::Copy,
            lpcm: AudioCodec::Flac,
            bitrate_kbps: 192,
            track_codecs: BTreeMap::new(),
        }
    }
}
