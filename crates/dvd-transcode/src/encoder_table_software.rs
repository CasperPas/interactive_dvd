//! Table rows of the software encoders. SVT-AV1 is bundled with InterDVD's
//! ffmpeg; x265, x264, libvpx VP9 and FFV1 are used only when the ffmpeg
//! chosen by the user lists them (the bundled build does not).

use crate::encode_settings::VideoCodec;
use crate::encoder_arguments::{
    ffv1_arguments, svt_av1_arguments, vp9_arguments, x264_arguments, x265_arguments,
};
use crate::encoder_catalog::{EncoderSpec, Format, PixelFormats, Route};
use crate::encoder_table_hardware::QUALITY;

/// SVT-AV1 speed presets, fastest first.
const SVT_PRESETS: &[&str] = &[
    "13", "12", "11", "10", "9", "8", "7", "6", "5", "4", "3", "2", "1", "0",
];
/// x264 and x265 speed presets, fastest first.
const X26X_PRESETS: &[&str] = &[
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
];
/// libvpx `-cpu-used`, fastest first.
const VP9_PRESETS: &[&str] = &["8", "7", "6", "5", "4", "3", "2", "1", "0"];
/// FFV1 has no speed presets.
const NO_PRESETS: &[&str] = &[];
/// No device options.
const NO_DEVICE: &[&str] = &[];

/// 8-bit `yuv420p`, 10-bit `yuv420p10le`.
const SOFTWARE_8_10: PixelFormats = PixelFormats {
    eight_bit: Some("yuv420p"),
    ten_bit: Some("yuv420p10le"),
};

pub const SOFTWARE_ENCODERS: &[EncoderSpec] = &[
    EncoderSpec {
        codec: VideoCodec::SvtAv1,
        name: "svt-av1",
        ffmpeg: "libsvtav1",
        label: "AV1 - SVT-AV1",
        format: Format::Av1,
        route: Route::Software,
        quality: Some(QUALITY),
        speed_presets: SVT_PRESETS,
        default_preset: "6",
        pixel_formats: SOFTWARE_8_10,
        upload_formats: None,
        device_args: NO_DEVICE,
        arguments: svt_av1_arguments,
    },
    EncoderSpec {
        codec: VideoCodec::X265,
        name: "x265",
        ffmpeg: "libx265",
        label: "HEVC - x265",
        format: Format::Hevc,
        route: Route::Software,
        quality: Some(QUALITY),
        speed_presets: X26X_PRESETS,
        default_preset: "medium",
        pixel_formats: SOFTWARE_8_10,
        upload_formats: None,
        device_args: NO_DEVICE,
        arguments: x265_arguments,
    },
    EncoderSpec {
        codec: VideoCodec::X264,
        name: "x264",
        ffmpeg: "libx264",
        label: "H.264 - x264",
        format: Format::H264,
        route: Route::Software,
        quality: Some(QUALITY),
        speed_presets: X26X_PRESETS,
        default_preset: "medium",
        pixel_formats: SOFTWARE_8_10,
        upload_formats: None,
        device_args: NO_DEVICE,
        arguments: x264_arguments,
    },
    EncoderSpec {
        codec: VideoCodec::Vp9,
        name: "vp9",
        ffmpeg: "libvpx-vp9",
        label: "VP9 - libvpx",
        format: Format::Vp9,
        route: Route::Software,
        quality: Some(QUALITY),
        speed_presets: VP9_PRESETS,
        default_preset: "4",
        pixel_formats: SOFTWARE_8_10,
        upload_formats: None,
        device_args: NO_DEVICE,
        arguments: vp9_arguments,
    },
    EncoderSpec {
        codec: VideoCodec::Ffv1,
        name: "ffv1",
        ffmpeg: "ffv1",
        label: "FFV1 - lossless (very large)",
        format: Format::Ffv1,
        route: Route::Software,
        quality: None,
        speed_presets: NO_PRESETS,
        default_preset: "",
        pixel_formats: SOFTWARE_8_10,
        upload_formats: None,
        device_args: NO_DEVICE,
        arguments: ffv1_arguments,
    },
];
