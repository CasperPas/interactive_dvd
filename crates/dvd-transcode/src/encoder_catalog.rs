//! The encoder table: one [`EncoderSpec`] per video encoder InterDVD knows.
//!
//! A row holds what the rest of the pipeline needs: the names, the format,
//! whether it runs on hardware, quality and speed ranges, pixel formats, the
//! device and upload filter a hardware encoder needs, and the function that
//! writes its rate-control options. Adding an encoder means adding a row; the
//! argument functions live in [`crate::encoder_arguments`].

use crate::encode_settings::{VideoCodec, VideoSettings};
use crate::encoder_table_hardware::HARDWARE_ENCODERS;
use crate::encoder_table_software::SOFTWARE_ENCODERS;

/// Compression format of an encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Av1,
    Hevc,
    H264,
    Vp9,
    Ffv1,
}

/// The device API of a hardware encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareKind {
    Nvenc,
    Qsv,
    Amf,
    Vaapi,
    VideoToolbox,
    MediaFoundation,
}

impl HardwareKind {
    /// Vendor or API name used in labels.
    pub fn label(self) -> &'static str {
        match self {
            Self::Nvenc => "NVIDIA NVENC",
            Self::Qsv => "Intel Quick Sync",
            Self::Amf => "AMD AMF",
            Self::Vaapi => "VAAPI",
            Self::VideoToolbox => "VideoToolbox",
            Self::MediaFoundation => "Media Foundation",
        }
    }
}

/// Software encoder, or hardware encoder of one device API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Software,
    Hardware(HardwareKind),
}

/// Constant-quality range offered and its default (lower is better).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualityRange {
    pub min: u8,
    pub max: u8,
    pub default: u8,
}

/// Pixel format names per bit depth; `None` means the encoder cannot make
/// that output here (the choice is then refused or greyed out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelFormats {
    pub eight_bit: Option<&'static str>,
    pub ten_bit: Option<&'static str>,
}

/// One encoder of the table.
#[derive(Debug)]
pub struct EncoderSpec {
    pub codec: VideoCodec,
    /// Name on the command line and in settings files.
    pub name: &'static str,
    /// ffmpeg encoder name (`-c:v`).
    pub ffmpeg: &'static str,
    /// Label in the window (`HEVC - NVIDIA NVENC`).
    pub label: &'static str,
    pub format: Format,
    pub route: Route,
    /// `None` for encoders without a quality setting (FFV1).
    pub quality: Option<QualityRange>,
    /// Speed presets, fastest first; empty when the encoder has none.
    pub speed_presets: &'static [&'static str],
    pub default_preset: &'static str,
    pub pixel_formats: PixelFormats,
    /// Pixel formats of frames uploaded to the device (VAAPI): a
    /// `format=..,hwupload` filter is appended to the chain instead of `-pix_fmt`.
    pub upload_formats: Option<PixelFormats>,
    /// Options placed before the input (device selection).
    pub device_args: &'static [&'static str],
    /// Rate control, quality and speed options (not the codec or pixel format).
    pub arguments: fn(&VideoSettings) -> Vec<String>,
}

impl EncoderSpec {
    pub fn is_hardware(&self) -> bool {
        matches!(self.route, Route::Hardware(_))
    }

    /// Bit-depth pixel format, `None` when the encoder has none here.
    pub fn pixel_format(&self, ten_bit: bool) -> Option<&'static str> {
        if ten_bit {
            self.pixel_formats.ten_bit
        } else {
            self.pixel_formats.eight_bit
        }
    }

    /// The filter steps that move frames to the device, if the encoder needs them.
    pub fn upload_filter(&self, ten_bit: bool) -> Option<String> {
        let formats = self.upload_formats?;
        let format = if ten_bit {
            formats.ten_bit
        } else {
            formats.eight_bit
        }?;
        Some(format!("format={format},hwupload"))
    }

    /// Whether the encoder can make this bit depth at all (table only; the
    /// probe decides whether it works on this machine).
    pub fn supports(&self, ten_bit: bool) -> bool {
        self.pixel_format(ten_bit).is_some() || self.upload_filter(ten_bit).is_some()
    }
}

/// The row of `codec`. Every codec has exactly one row (a test checks it).
pub fn spec(codec: VideoCodec) -> &'static EncoderSpec {
    all_specs()
        .find(|s| s.codec == codec)
        .expect("every video codec has an encoder table row")
}

/// Every row, hardware first.
pub fn all_specs() -> impl Iterator<Item = &'static EncoderSpec> {
    HARDWARE_ENCODERS.iter().chain(SOFTWARE_ENCODERS.iter())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_codec_has_exactly_one_row() {
        for codec in VideoCodec::ALL {
            let rows = all_specs().filter(|s| s.codec == codec).count();
            assert_eq!(rows, 1, "{}", codec.name());
        }
        assert_eq!(all_specs().count(), VideoCodec::ALL.len());
    }

    #[test]
    fn serialized_names_are_the_table_names() {
        for codec in VideoCodec::ALL {
            let json = serde_json::to_string(&codec).expect("serialize");
            assert_eq!(json, format!("\"{}\"", codec.name()));
        }
    }

    #[test]
    fn default_presets_are_speed_presets_or_empty() {
        for s in all_specs() {
            if s.speed_presets.is_empty() {
                assert_eq!(s.default_preset, "", "{}", s.name);
            } else {
                assert!(s.speed_presets.contains(&s.default_preset), "{}", s.name);
            }
        }
    }
}
