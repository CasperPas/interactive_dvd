//! Keys an extra option may put in an encoder's dictionary option
//! (`svtav1-params`, `x265-params`, `x264-params`). Only keys that tune the
//! picture or the speed are listed. Keys that move keyframes or GOP
//! boundaries, read or write files, set rate control or quality, set the
//! bit depth, size, colour, frame rate or frame count, or duplicate an
//! option InterDVD or the Advanced section already sets are left out, and so
//! is every key not named here. Each entry is the key and a sample value that
//! the encoder accepts; the real-ffmpeg test checks every sample.
//!
//! Names come from the encoders' own option lists for the pinned versions:
//! SVT-AV1 4.3.0 (through FFmpeg 9.1), x265 (the libx265 of FFmpeg 9.1 builds)
//! and x264 (libx264 of FFmpeg 9.1 builds).

use crate::encode_settings::VideoCodec;

/// `(key, sample value)` pairs of the SVT-AV1 dictionary.
const SVT_AV1_KEYS: &[(&str, &str)] = &[
    ("enable-overlays", "0"),
    ("enable-tf", "1"),
    ("enable-cdef", "1"),
    ("enable-restoration", "1"),
    ("enable-dlf", "1"),
    ("enable-qm", "1"),
    ("qm-min", "0"),
    ("qm-max", "15"),
    ("chroma-qm-min", "0"),
    ("chroma-qm-max", "15"),
    ("ac-bias", "1.0"),
    ("scm", "0"),
    ("tile-rows", "0"),
    ("enable-variance-boost", "0"),
    ("variance-boost-strength", "2"),
    ("variance-octile", "5"),
    ("variance-boost-curve", "0"),
    ("enable-intrabc", "1"),
    ("hbd-mds", "0"),
];

/// `(key, sample value)` pairs of the x265 dictionary.
const X265_KEYS: &[(&str, &str)] = &[
    ("ref", "3"),
    ("me", "hex"),
    ("subme", "7"),
    ("merange", "24"),
    ("rd", "3"),
    ("rdoq-level", "2"),
    ("psy-rd", "2.0"),
    ("psy-rdoq", "1.0"),
    ("ssim-rd", "1"),
    ("ctu", "32"),
    ("min-cu-size", "8"),
    ("max-tu-size", "32"),
    ("tu-intra-depth", "2"),
    ("tu-inter-depth", "2"),
    ("limit-tu", "0"),
    ("weightp", "1"),
    ("weightb", "1"),
    ("rect", "1"),
    ("amp", "1"),
    ("early-skip", "1"),
    ("fast-intra", "1"),
    ("b-intra", "1"),
    ("tskip", "1"),
    ("tskip-fast", "1"),
    ("strong-intra-smoothing", "1"),
    ("constrained-intra", "0"),
    ("signhide", "1"),
    ("sao", "1"),
    ("sao-non-deblock", "1"),
    ("deblock", "0,0"),
    ("limit-refs", "3"),
    ("limit-modes", "1"),
    ("nr-intra", "0"),
    ("nr-inter", "0"),
    ("aq-mode", "3"),
    ("aq-strength", "1.0"),
    ("hme", "1"),
    ("pmode", "1"),
    ("pme", "1"),
];

/// `(key, sample value)` pairs of the x264 dictionary.
const X264_KEYS: &[(&str, &str)] = &[
    ("ref", "3"),
    ("me", "hex"),
    ("subme", "7"),
    ("merange", "24"),
    ("trellis", "1"),
    ("psy", "1"),
    ("psy-rd", "1.0,0.0"),
    ("deblock", "0,0"),
    ("weightp", "1"),
    ("weightb", "1"),
    ("8x8dct", "1"),
    ("fast-pskip", "1"),
    ("mixed-refs", "1"),
    ("chroma-me", "1"),
    ("partitions", "p8x8,b8x8"),
    ("direct", "spatial"),
    ("dct-decimate", "1"),
    ("nr", "0"),
    ("aq-mode", "1"),
    ("aq-strength", "1.0"),
    ("constrained-intra", "0"),
];

/// The dictionary option of `codec` and the keys InterDVD allows in it, with
/// a sample value for each. `None` for an encoder without a dictionary option
/// that InterDVD allows (the Quick Sync `qsv_params` among them).
pub fn allowed_dictionary(
    codec: VideoCodec,
) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
    match codec {
        VideoCodec::SvtAv1 => Some(("svtav1-params", SVT_AV1_KEYS)),
        VideoCodec::X265 => Some(("x265-params", X265_KEYS)),
        VideoCodec::X264 => Some(("x264-params", X264_KEYS)),
        _ => None,
    }
}
