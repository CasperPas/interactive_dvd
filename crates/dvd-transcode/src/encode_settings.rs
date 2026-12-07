//! Encoder settings and the named presets.
//!
//! Video: AV1 or HEVC through a software encoder (SVT-AV1, x265) or a
//! hardware one (NVENC, Quick Sync, AMF), with a quality value (CRF or the
//! encoder's constant-quality equivalent) and a speed preset. Audio: AC3,
//! DTS and MPEG audio are copied by default, LPCM becomes FLAC; either can
//! be re-encoded to Opus or AAC instead.

use std::collections::BTreeMap;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::ffmpeg_locator::is_hardware_encoder;

/// Video encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VideoCodec {
    SvtAv1,
    Av1Nvenc,
    Av1Qsv,
    Av1Amf,
    X265,
    HevcNvenc,
    HevcQsv,
    HevcAmf,
    HevcVideotoolbox,
}

impl VideoCodec {
    pub const ALL: [VideoCodec; 9] = [
        Self::SvtAv1,
        Self::Av1Nvenc,
        Self::Av1Qsv,
        Self::Av1Amf,
        Self::X265,
        Self::HevcNvenc,
        Self::HevcQsv,
        Self::HevcAmf,
        Self::HevcVideotoolbox,
    ];

    /// ffmpeg encoder name.
    pub fn encoder(self) -> &'static str {
        match self {
            Self::SvtAv1 => "libsvtav1",
            Self::Av1Nvenc => "av1_nvenc",
            Self::Av1Qsv => "av1_qsv",
            Self::Av1Amf => "av1_amf",
            Self::X265 => "libx265",
            Self::HevcNvenc => "hevc_nvenc",
            Self::HevcQsv => "hevc_qsv",
            Self::HevcAmf => "hevc_amf",
            Self::HevcVideotoolbox => "hevc_videotoolbox",
        }
    }

    /// Name used on the command line (`svt-av1`, `hevc-nvenc`, ...).
    pub fn name(self) -> &'static str {
        match self {
            Self::SvtAv1 => "svt-av1",
            Self::Av1Nvenc => "av1-nvenc",
            Self::Av1Qsv => "av1-qsv",
            Self::Av1Amf => "av1-amf",
            Self::X265 => "x265",
            Self::HevcNvenc => "hevc-nvenc",
            Self::HevcQsv => "hevc-qsv",
            Self::HevcAmf => "hevc-amf",
            Self::HevcVideotoolbox => "hevc-videotoolbox",
        }
    }

    pub fn is_av1(self) -> bool {
        matches!(
            self,
            Self::SvtAv1 | Self::Av1Nvenc | Self::Av1Qsv | Self::Av1Amf
        )
    }

    pub fn is_hardware(self) -> bool {
        is_hardware_encoder(self.encoder())
    }

    /// The software encoder of the same format, named in errors when a
    /// hardware encoder is missing.
    pub fn software_fallback(self) -> Self {
        if self.is_av1() {
            Self::SvtAv1
        } else {
            Self::X265
        }
    }

    /// Default speed preset of the encoder.
    pub fn default_preset(self) -> &'static str {
        match self {
            Self::SvtAv1 => "6",
            Self::X265 => "medium",
            Self::Av1Nvenc | Self::HevcNvenc => "p5",
            Self::Av1Qsv | Self::HevcQsv => "medium",
            Self::Av1Amf | Self::HevcAmf => "balanced",
            // VideoToolbox has no speed preset; its quality is the only knob.
            Self::HevcVideotoolbox => "",
        }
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
