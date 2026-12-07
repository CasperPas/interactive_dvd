//! Named presets and the up-front check of settings against the encoders
//! the detected ffmpeg can actually use.

use std::str::FromStr;

use crate::encode_settings::{AudioCodec, AudioSettings, Deinterlace, VideoCodec, VideoSettings};
use crate::error::{Result, TranscodeError};
use crate::ffmpeg_locator::FfmpegTools;

/// Hardware HEVC encoders tried, in order, by the hardware preset.
const HARDWARE_HEVC: [VideoCodec; 4] = [
    VideoCodec::HevcNvenc,
    VideoCodec::HevcQsv,
    VideoCodec::HevcAmf,
    VideoCodec::HevcVideotoolbox,
];

/// The named presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// SVT-AV1, 10-bit, CRF 24, no deinterlacing (keeps the source fields).
    ArchivalAv1,
    /// First usable hardware HEVC encoder (NVENC, Quick Sync, AMF, then
    /// VideoToolbox), quality 24, bwdif.
    FastHevcHardware,
    /// x265 10-bit CRF 20, bwdif, scaled to 1080 lines.
    BalancedUpscale,
}

impl Preset {
    pub const ALL: [Preset; 3] = [
        Self::ArchivalAv1,
        Self::FastHevcHardware,
        Self::BalancedUpscale,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ArchivalAv1 => "archival-av1",
            Self::FastHevcHardware => "fast-hevc-hardware",
            Self::BalancedUpscale => "balanced-upscale",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ArchivalAv1 => "Archival AV1 10-bit",
            Self::FastHevcHardware => "Fast HEVC Hardware",
            Self::BalancedUpscale => "Balanced Upscale",
        }
    }

    /// The preset's settings for these tools; `None` when its encoder is
    /// not usable (e.g. no hardware HEVC encoder works).
    pub fn settings(self, tools: &FfmpegTools) -> Option<(VideoSettings, AudioSettings)> {
        let video = |codec: VideoCodec, quality, ten_bit, deinterlace, upscale| VideoSettings {
            codec,
            quality,
            preset: codec.default_preset().to_owned(),
            ten_bit,
            deinterlace,
            upscale,
        };
        let v = match self {
            Self::ArchivalAv1 => video(VideoCodec::SvtAv1, 24, true, Deinterlace::Off, false),
            Self::FastHevcHardware => {
                let codec = HARDWARE_HEVC
                    .into_iter()
                    .find(|c| tools.encoder_usable(c.encoder()))?;
                video(codec, 24, false, Deinterlace::Bwdif, false)
            }
            Self::BalancedUpscale => video(VideoCodec::X265, 20, true, Deinterlace::Bwdif, true),
        };
        tools
            .encoder_usable(v.codec.encoder())
            .then(|| (v, AudioSettings::default()))
    }

    /// Presets whose encoder the tools can use.
    pub fn available(tools: &FfmpegTools) -> Vec<Preset> {
        Self::ALL
            .into_iter()
            .filter(|p| p.settings(tools).is_some())
            .collect()
    }
}

impl FromStr for Preset {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|p| p.name() == s)
            .ok_or_else(|| format!("unknown preset {s:?}"))
    }
}

impl VideoCodec {
    /// Speed presets the encoder accepts, fastest first.
    pub fn speed_presets(self) -> &'static [&'static str] {
        match self {
            Self::SvtAv1 => &[
                "13", "12", "11", "10", "9", "8", "7", "6", "5", "4", "3", "2", "1", "0",
            ],
            Self::X265 => &[
                "ultrafast",
                "superfast",
                "veryfast",
                "faster",
                "fast",
                "medium",
                "slow",
                "slower",
                "veryslow",
                "placebo",
            ],
            Self::Av1Nvenc | Self::HevcNvenc => &["p1", "p2", "p3", "p4", "p5", "p6", "p7"],
            Self::Av1Qsv | Self::HevcQsv => &[
                "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow",
            ],
            Self::Av1Amf | Self::HevcAmf => &["speed", "balanced", "quality"],
            Self::HevcVideotoolbox => &[],
        }
    }
}

/// Fails with a clear message when a chosen encoder is missing or unusable,
/// naming the software fallback for hardware encoders.
pub fn check_settings(
    tools: &FfmpegTools,
    video: &VideoSettings,
    audio: &AudioSettings,
) -> Result<()> {
    let codec = video.codec;
    if !tools.encoder_usable(codec.encoder()) {
        let hint = if codec.is_hardware() {
            format!(
                "; use the software encoder {} instead",
                codec.software_fallback().name()
            )
        } else {
            String::new()
        };
        return Err(TranscodeError::Tools(format!(
            "ffmpeg {} cannot use the video encoder {}{hint}",
            tools.version,
            codec.encoder()
        )));
    }
    if matches!(audio.compressed, AudioCodec::Flac) {
        return Err(TranscodeError::Settings(
            "AC3/DTS/MPEG audio can be copied or re-encoded to opus or aac, not flac".into(),
        ));
    }
    if matches!(audio.lpcm, AudioCodec::Copy) {
        return Err(TranscodeError::Settings(
            "LPCM cannot be copied into Matroska; use flac, opus or aac".into(),
        ));
    }
    let chosen = [audio.compressed, audio.lpcm];
    for codec in chosen
        .into_iter()
        .chain(audio.track_codecs.values().copied())
    {
        if let Some(encoder) = audio_encoder(codec)
            && !tools.encoders.contains(encoder)
        {
            return Err(TranscodeError::Tools(format!(
                "ffmpeg {} has no {encoder} audio encoder",
                tools.version
            )));
        }
    }
    Ok(())
}

/// ffmpeg encoder of an audio codec (`None` for copy).
pub fn audio_encoder(codec: AudioCodec) -> Option<&'static str> {
    match codec {
        AudioCodec::Copy => None,
        AudioCodec::Flac => Some("flac"),
        AudioCodec::Opus => Some("libopus"),
        AudioCodec::Aac => Some("aac"),
    }
}
