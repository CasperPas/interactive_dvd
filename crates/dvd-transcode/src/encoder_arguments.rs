//! ffmpeg options of each encoder family: quality, speed and the rate
//! control of the encoder. The codec name, the pixel format and the device
//! or upload filter come from the table row, not from here.
//!
//! Each function writes the constant-quality arguments, or, when the
//! advanced option `bitrate` is set, the encoder's average-bitrate arguments
//! in their place. Without the option the output is the same as before the
//! option existed.

use crate::encode_settings::VideoSettings;
use crate::encoder_options::bitrate_kbps;
use crate::ffmpeg_command::{strings, videotoolbox_quality};

/// Keyframe option shared by the NVIDIA, AMD and Intel encoders that take it.
const FORCED_IDR: [&str; 2] = ["-forced_idr", "1"];

/// The quality arguments `quality`, or with an average bitrate the flags
/// `bitrate_flags` followed by `-b:v <kbit/s>k`.
fn rate_or_quality(v: &VideoSettings, quality: Vec<String>, bitrate_flags: &[&str]) -> Vec<String> {
    match bitrate_kbps(v) {
        None => quality,
        Some(kbps) => {
            let mut a = strings(bitrate_flags);
            a.extend(["-b:v".to_owned(), format!("{kbps}k")]);
            a
        }
    }
}

/// SVT-AV1: CRF and preset.
pub fn svt_av1_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = rate_or_quality(v, strings(&["-crf", &q]), &[]);
    a.extend(strings(&["-preset", &v.preset]));
    a
}

/// libx265: CRF, preset, forced keyframes and quiet parameters.
pub fn x265_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = rate_or_quality(v, strings(&["-crf", &q]), &[]);
    a.extend(strings(&[
        "-preset",
        &v.preset,
        "-forced-idr",
        "1",
        "-x265-params",
        "log-level=error",
    ]));
    a
}

/// libx264: CRF, preset and forced keyframes.
pub fn x264_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = rate_or_quality(v, strings(&["-crf", &q]), &[]);
    a.extend(strings(&["-preset", &v.preset, "-forced-idr", "1"]));
    a
}

/// libvpx VP9: constant-quality CRF with unconstrained bitrate, and the speed.
pub fn vp9_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = rate_or_quality(v, strings(&["-crf", &q, "-b:v", "0"]), &[]);
    a.extend(strings(&["-cpu-used", &v.preset]));
    a
}

/// FFV1 is lossless and has neither quality nor speed options. Every frame is
/// a keyframe (GOP of 1): with the default GOP the forced keyframe at a cell
/// start is ignored.
pub fn ffv1_arguments(_: &VideoSettings) -> Vec<String> {
    strings(&["-g", "1"])
}

/// NVENC (AV1, HEVC, H.264): variable bitrate capped by the constant quality,
/// or a variable bitrate with the average set.
pub fn nvenc_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = strings(&["-preset", &v.preset]);
    a.extend(rate_or_quality(
        v,
        strings(&["-rc", "vbr", "-cq", &q, "-b:v", "0"]),
        &["-rc", "vbr"],
    ));
    a.extend(strings(&["-forced-idr", "1"]));
    a
}

/// Quick Sync (AV1, HEVC, H.264).
pub fn qsv_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = strings(&["-preset", &v.preset]);
    a.extend(rate_or_quality(v, strings(&["-global_quality", &q]), &[]));
    a.extend(FORCED_IDR.map(str::to_owned));
    a
}

/// Quick Sync VP9: the quality and preset only, no forced keyframe option.
pub fn qsv_vp9_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = strings(&["-preset", &v.preset]);
    a.extend(rate_or_quality(v, strings(&["-global_quality", &q]), &[]));
    a
}

/// AMD AMF (AV1, HEVC, H.264): constant QP for I and P frames.
pub fn amf_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    let mut a = strings(&["-quality", &v.preset]);
    a.extend(rate_or_quality(
        v,
        strings(&["-rc", "cqp", "-qp_i", &q, "-qp_p", &q]),
        &["-rc", "vbr_peak"],
    ));
    a.extend(FORCED_IDR.map(str::to_owned));
    a
}

/// VAAPI (AV1, HEVC, H.264, VP9): constant QP. The device and the upload
/// filter come from the table row.
pub fn vaapi_arguments(v: &VideoSettings) -> Vec<String> {
    let q = v.quality.to_string();
    rate_or_quality(
        v,
        strings(&["-rc_mode", "CQP", "-qp", &q]),
        &["-rc_mode", "VBR"],
    )
}

/// VideoToolbox (HEVC, H.264): a quality scale of its own, from the CRF-like value.
pub fn videotoolbox_arguments(v: &VideoSettings) -> Vec<String> {
    let vt = videotoolbox_quality(v.quality).to_string();
    rate_or_quality(v, strings(&["-q:v", &vt]), &[])
}

/// Media Foundation (AV1, HEVC, H.264): quality scale 1..=100, higher is better.
pub fn media_foundation_arguments(v: &VideoSettings) -> Vec<String> {
    let mf = videotoolbox_quality(v.quality).to_string();
    rate_or_quality(
        v,
        strings(&["-rate_control", "quality", "-quality", &mf]),
        &["-rate_control", "pc_vbr"],
    )
}
