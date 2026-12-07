//! Pinned ffmpeg arguments and serialized settings of every video codec.
//!
//! The values are the ones the packer produced before the encoder table
//! existed, at quality 24, the codec's default speed preset and no
//! deinterlacing or upscale. A change here is a change to what ffmpeg runs or
//! to the settings files and the encode fingerprint, so it must be deliberate.

use dvd_transcode::ffmpeg_command::video_codec_args;
use dvd_transcode::{Deinterlace, VideoCodec, VideoSettings};

fn settings(codec: VideoCodec, ten_bit: bool) -> VideoSettings {
    VideoSettings {
        codec,
        quality: 24,
        preset: codec.default_preset().to_owned(),
        ten_bit,
        deinterlace: Deinterlace::Off,
        upscale: false,
        advanced: Default::default(),
    }
}

/// Checks the arguments and the settings JSON of one codec and bit depth.
fn assert_pinned(codec: VideoCodec, ten_bit: bool, args: &[&str], json: &str) {
    let v = settings(codec, ten_bit);
    let expected: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    assert_eq!(
        video_codec_args(&v),
        expected,
        "arguments of {}",
        codec.name()
    );
    let loaded: VideoSettings = serde_json::from_str(json).expect("saved settings load");
    assert_eq!(
        loaded,
        v,
        "saved settings of {} load unchanged",
        codec.name()
    );
    assert_eq!(
        serde_json::to_string(&v).expect("settings serialize"),
        json,
        "settings of {}",
        codec.name()
    );
}

#[test]
fn svt_av1_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::SvtAv1,
        false,
        &[
            "-c:v",
            "libsvtav1",
            "-crf",
            "24",
            "-preset",
            "6",
            "-pix_fmt",
            "yuv420p",
        ],
        r#"{"codec":"svt-av1","quality":24,"preset":"6","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::SvtAv1,
        true,
        &[
            "-c:v",
            "libsvtav1",
            "-crf",
            "24",
            "-preset",
            "6",
            "-pix_fmt",
            "yuv420p10le",
        ],
        r#"{"codec":"svt-av1","quality":24,"preset":"6","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn av1_nvenc_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::Av1Nvenc,
        false,
        &[
            "-c:v",
            "av1_nvenc",
            "-preset",
            "p5",
            "-rc",
            "vbr",
            "-cq",
            "24",
            "-b:v",
            "0",
            "-forced-idr",
            "1",
            "-pix_fmt",
            "yuv420p",
        ],
        r#"{"codec":"av1-nvenc","quality":24,"preset":"p5","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::Av1Nvenc,
        true,
        &[
            "-c:v",
            "av1_nvenc",
            "-preset",
            "p5",
            "-rc",
            "vbr",
            "-cq",
            "24",
            "-b:v",
            "0",
            "-forced-idr",
            "1",
            "-pix_fmt",
            "p010le",
        ],
        r#"{"codec":"av1-nvenc","quality":24,"preset":"p5","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn av1_qsv_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::Av1Qsv,
        false,
        &[
            "-c:v",
            "av1_qsv",
            "-preset",
            "medium",
            "-global_quality",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "nv12",
        ],
        r#"{"codec":"av1-qsv","quality":24,"preset":"medium","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::Av1Qsv,
        true,
        &[
            "-c:v",
            "av1_qsv",
            "-preset",
            "medium",
            "-global_quality",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "p010le",
        ],
        r#"{"codec":"av1-qsv","quality":24,"preset":"medium","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn av1_amf_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::Av1Amf,
        false,
        &[
            "-c:v",
            "av1_amf",
            "-quality",
            "balanced",
            "-rc",
            "cqp",
            "-qp_i",
            "24",
            "-qp_p",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "yuv420p",
        ],
        r#"{"codec":"av1-amf","quality":24,"preset":"balanced","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::Av1Amf,
        true,
        &[
            "-c:v",
            "av1_amf",
            "-quality",
            "balanced",
            "-rc",
            "cqp",
            "-qp_i",
            "24",
            "-qp_p",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "p010le",
        ],
        r#"{"codec":"av1-amf","quality":24,"preset":"balanced","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn x265_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::X265,
        false,
        &[
            "-c:v",
            "libx265",
            "-crf",
            "24",
            "-preset",
            "medium",
            "-forced-idr",
            "1",
            "-x265-params",
            "log-level=error",
            "-pix_fmt",
            "yuv420p",
        ],
        r#"{"codec":"x265","quality":24,"preset":"medium","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::X265,
        true,
        &[
            "-c:v",
            "libx265",
            "-crf",
            "24",
            "-preset",
            "medium",
            "-forced-idr",
            "1",
            "-x265-params",
            "log-level=error",
            "-pix_fmt",
            "yuv420p10le",
        ],
        r#"{"codec":"x265","quality":24,"preset":"medium","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn hevc_nvenc_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::HevcNvenc,
        false,
        &[
            "-c:v",
            "hevc_nvenc",
            "-preset",
            "p5",
            "-rc",
            "vbr",
            "-cq",
            "24",
            "-b:v",
            "0",
            "-forced-idr",
            "1",
            "-pix_fmt",
            "yuv420p",
        ],
        r#"{"codec":"hevc-nvenc","quality":24,"preset":"p5","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::HevcNvenc,
        true,
        &[
            "-c:v",
            "hevc_nvenc",
            "-preset",
            "p5",
            "-rc",
            "vbr",
            "-cq",
            "24",
            "-b:v",
            "0",
            "-forced-idr",
            "1",
            "-pix_fmt",
            "p010le",
        ],
        r#"{"codec":"hevc-nvenc","quality":24,"preset":"p5","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn hevc_qsv_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::HevcQsv,
        false,
        &[
            "-c:v",
            "hevc_qsv",
            "-preset",
            "medium",
            "-global_quality",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "nv12",
        ],
        r#"{"codec":"hevc-qsv","quality":24,"preset":"medium","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::HevcQsv,
        true,
        &[
            "-c:v",
            "hevc_qsv",
            "-preset",
            "medium",
            "-global_quality",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "p010le",
        ],
        r#"{"codec":"hevc-qsv","quality":24,"preset":"medium","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn hevc_amf_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::HevcAmf,
        false,
        &[
            "-c:v",
            "hevc_amf",
            "-quality",
            "balanced",
            "-rc",
            "cqp",
            "-qp_i",
            "24",
            "-qp_p",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "yuv420p",
        ],
        r#"{"codec":"hevc-amf","quality":24,"preset":"balanced","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::HevcAmf,
        true,
        &[
            "-c:v",
            "hevc_amf",
            "-quality",
            "balanced",
            "-rc",
            "cqp",
            "-qp_i",
            "24",
            "-qp_p",
            "24",
            "-forced_idr",
            "1",
            "-pix_fmt",
            "p010le",
        ],
        r#"{"codec":"hevc-amf","quality":24,"preset":"balanced","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}

#[test]
fn hevc_videotoolbox_arguments_and_settings_are_pinned() {
    assert_pinned(
        VideoCodec::HevcVideotoolbox,
        false,
        &[
            "-c:v",
            "hevc_videotoolbox",
            "-q:v",
            "60",
            "-pix_fmt",
            "yuv420p",
        ],
        r#"{"codec":"hevc-videotoolbox","quality":24,"preset":"","ten_bit":false,"deinterlace":"off","upscale":false}"#,
    );
    assert_pinned(
        VideoCodec::HevcVideotoolbox,
        true,
        &[
            "-c:v",
            "hevc_videotoolbox",
            "-q:v",
            "60",
            "-pix_fmt",
            "p010le",
        ],
        r#"{"codec":"hevc-videotoolbox","quality":24,"preset":"","ten_bit":true,"deinterlace":"off","upscale":false}"#,
    );
}
