//! Which advanced options each encoder offers, and how each one is written.
//! An encoder not listed here offers none (FFV1 has no rate control).
//! The lists are what the window shows and what `--encoder-option` accepts;
//! `tests` checks every target name against the ffmpeg encoders that ship.

use crate::encode_settings::VideoCodec;
use crate::encoder_option_spec::{OptionKind, OptionSpec, Target};

const KBPS: OptionKind = OptionKind::Int {
    min: 100,
    max: 200_000,
};
const SWITCH: &[(&str, &str)] = &[("1", "on"), ("0", "off")];

const BITRATE: OptionSpec = OptionSpec {
    id: "bitrate",
    label: "Average bitrate",
    help: "kbit/s. Replaces the constant quality; the Quality slider is not used then.",
    kind: KBPS,
    default: "4000",
    target: Target::Bitrate,
};
const MAXRATE: OptionSpec = OptionSpec {
    id: "maxrate",
    label: "Maximum rate",
    help: "kbit/s peak. Needs an average bitrate.",
    kind: KBPS,
    default: "6000",
    target: Target::MaxRate,
};
const KEYFRAME: OptionSpec = OptionSpec {
    id: "keyframe-seconds",
    label: "Keyframe every",
    help: "Longest distance between keyframes, in seconds. Cell starts are keyframes too.",
    kind: OptionKind::Int { min: 1, max: 600 },
    default: "10",
    target: Target::KeyframeSeconds,
};
const BFRAMES: OptionSpec = OptionSpec {
    id: "bframes",
    label: "B-frames",
    help: "B-frames between references. 0 turns them off.",
    kind: OptionKind::Int { min: 0, max: 16 },
    default: "3",
    target: Target::Flag("bf"),
};
const REFS: OptionSpec = OptionSpec {
    id: "refs",
    label: "Reference frames",
    help: "Frames a frame may predict from.",
    kind: OptionKind::Int { min: 1, max: 16 },
    default: "4",
    target: Target::Flag("refs"),
};

const NV_LOOKAHEAD: OptionSpec = OptionSpec {
    id: "lookahead",
    label: "Look-ahead",
    help: "Frames read ahead for rate control. 0 turns it off.",
    kind: OptionKind::Int { min: 0, max: 250 },
    default: "32",
    target: Target::Flag("rc-lookahead"),
};
const NV_BREF: OptionSpec = OptionSpec {
    id: "b-refs",
    label: "B-frames as references",
    help: "Which B-frames later frames may use as references.",
    kind: OptionKind::Choice(&[
        ("-1", "automatic"),
        ("0", "off"),
        ("1", "every B-frame"),
        ("2", "middle B-frame"),
    ]),
    default: "2",
    target: Target::Flag("b_ref_mode"),
};
const NV_TUNE: OptionSpec = OptionSpec {
    id: "tune",
    label: "Tuning",
    help: "What the NVIDIA encoder optimises for.",
    kind: OptionKind::Choice(&[
        ("hq", "high quality"),
        ("uhq", "ultra high quality"),
        ("ll", "low latency"),
        ("ull", "ultra low latency"),
        ("lossless", "lossless"),
    ]),
    default: "hq",
    target: Target::Flag("tune"),
};
const NV_MULTIPASS: OptionSpec = OptionSpec {
    id: "multipass",
    label: "Multipass",
    help: "A first pass that helps rate control. Slower.",
    kind: OptionKind::Choice(&[
        ("disabled", "off"),
        ("qres", "quarter resolution first pass"),
        ("fullres", "full resolution first pass"),
    ]),
    default: "qres",
    target: Target::Flag("multipass"),
};
const NV_GPU: OptionSpec = OptionSpec {
    id: "gpu",
    label: "GPU number",
    help: "Which NVIDIA GPU encodes; the first is 0.",
    kind: OptionKind::Int { min: 0, max: 15 },
    default: "0",
    target: Target::Flag("gpu"),
};
const NV_SPATIAL_AQ: OptionSpec = OptionSpec {
    id: "spatial-aq",
    label: "Spatial adaptive quantisation",
    help: "Spends more bits on flat areas where banding shows.",
    kind: OptionKind::Choice(SWITCH),
    default: "1",
    target: Target::Flag("spatial-aq"),
};
const NV_TEMPORAL_AQ: OptionSpec = OptionSpec {
    id: "temporal-aq",
    label: "Temporal adaptive quantisation",
    help: "Adapts the quantiser over time.",
    kind: OptionKind::Choice(SWITCH),
    default: "0",
    target: Target::Flag("temporal-aq"),
};
const NV_AQ_STRENGTH: OptionSpec = OptionSpec {
    id: "aq-strength",
    label: "Adaptive quantisation strength",
    help: "Strength of spatial adaptive quantisation (1 weak, 15 strong).",
    kind: OptionKind::Int { min: 1, max: 15 },
    default: "8",
    target: Target::Flag("aq-strength"),
};

const QSV_LOOKAHEAD: OptionSpec = OptionSpec {
    id: "lookahead",
    label: "Look-ahead",
    help: "Frames read ahead for rate control. 0 turns it off.",
    kind: OptionKind::Int { min: 0, max: 100 },
    default: "32",
    target: Target::Flag("look_ahead_depth"),
};

const SVT_LOOKAHEAD: OptionSpec = OptionSpec {
    id: "lookahead",
    label: "Look-ahead",
    help: "Frames read ahead. More is slower and can compress better.",
    kind: OptionKind::Int { min: 0, max: 120 },
    default: "40",
    target: Target::Param {
        option: "svtav1-params",
        key: "lookahead",
    },
};
const SVT_AQ: OptionSpec = OptionSpec {
    id: "aq-mode",
    label: "Adaptive quantisation",
    help: "0 off, 1 default, 2 variance based.",
    kind: OptionKind::Int { min: 0, max: 2 },
    default: "2",
    target: Target::Param {
        option: "svtav1-params",
        key: "aq-mode",
    },
};
const SVT_TUNE: OptionSpec = OptionSpec {
    id: "tune",
    label: "Tuning",
    help: "What the SVT-AV1 encoder optimises for.",
    kind: OptionKind::Choice(&[("0", "visual quality"), ("1", "PSNR"), ("2", "SSIM")]),
    default: "0",
    target: Target::Param {
        option: "svtav1-params",
        key: "tune",
    },
};
const FILM_GRAIN: OptionSpec = OptionSpec {
    id: "film-grain",
    label: "Film grain",
    help: "Synthesised grain strength, 0 off. Keeps grain the disc has; smaller files.",
    kind: OptionKind::Int { min: 0, max: 50 },
    default: "8",
    target: Target::Param {
        option: "svtav1-params",
        key: "film-grain",
    },
};
const FILM_GRAIN_DENOISE: OptionSpec = OptionSpec {
    id: "film-grain-denoise",
    label: "Film grain denoise",
    help: "Removes grain before the grain is synthesised again.",
    kind: OptionKind::Choice(SWITCH),
    default: "1",
    target: Target::Param {
        option: "svtav1-params",
        key: "film-grain-denoise",
    },
};
const SHARPNESS: OptionSpec = OptionSpec {
    id: "sharpness",
    label: "Sharpness",
    help: "-7 softest to 7 sharpest.",
    kind: OptionKind::Int { min: -7, max: 7 },
    default: "0",
    target: Target::Param {
        option: "svtav1-params",
        key: "sharpness",
    },
};
const TILE_COLUMNS: OptionSpec = OptionSpec {
    id: "tile-columns",
    label: "Tile columns",
    help: "log2 of the tile columns; more tiles encode faster on many cores.",
    kind: OptionKind::Int { min: 0, max: 6 },
    default: "0",
    target: Target::Param {
        option: "svtav1-params",
        key: "tile-columns",
    },
};

const X26_TUNE: OptionSpec = OptionSpec {
    id: "tune",
    label: "Tuning",
    help: "What the software encoder optimises for.",
    kind: OptionKind::Choice(&[
        ("film", "film"),
        ("animation", "animation"),
        ("grain", "grain"),
        ("stillimage", "still image"),
        ("psnr", "PSNR"),
        ("ssim", "SSIM"),
        ("fastdecode", "fast decode"),
        ("zerolatency", "zero latency"),
    ]),
    default: "film",
    target: Target::Flag("tune"),
};
const X265_PROFILE: OptionSpec = OptionSpec {
    id: "profile",
    label: "Profile",
    help: "Encoder profile. Must match the bit depth (main10 for 10-bit).",
    kind: OptionKind::Choice(&[
        ("main", "main"),
        ("main10", "main 10"),
        ("mainstillpicture", "main still picture"),
    ]),
    default: "main10",
    target: Target::Flag("profile"),
};
const X264_PROFILE: OptionSpec = OptionSpec {
    id: "profile",
    label: "Profile",
    help: "Encoder profile. Must match the bit depth (high10 for 10-bit).",
    kind: OptionKind::Choice(&[
        ("baseline", "baseline"),
        ("main", "main"),
        ("high", "high"),
        ("high10", "high 10"),
        ("high422", "high 4:2:2"),
    ]),
    default: "high",
    target: Target::Flag("profile"),
};

const VP9_DEADLINE: OptionSpec = OptionSpec {
    id: "deadline",
    label: "Deadline",
    help: "good is the usual choice; best is slower and smaller.",
    kind: OptionKind::Choice(&[("good", "good"), ("best", "best"), ("realtime", "realtime")]),
    default: "good",
    target: Target::Flag("deadline"),
};
const VP9_ROW_MT: OptionSpec = OptionSpec {
    id: "row-mt",
    label: "Row threads",
    help: "Encodes the rows of a frame on several threads.",
    kind: OptionKind::Choice(SWITCH),
    default: "1",
    target: Target::Flag("row-mt"),
};
const VP9_ALT_REF: OptionSpec = OptionSpec {
    id: "alt-ref",
    label: "Alt-ref frames",
    help: "Hidden future frames used as references (two-pass only; off here).",
    kind: OptionKind::Choice(&[("0", "off"), ("1", "on")]),
    default: "1",
    target: Target::Flag("auto-alt-ref"),
};

/// Rate control and keyframes only (Quick Sync VP9, Media Foundation, VideoToolbox).
const RATE: [&OptionSpec; 2] = [&BITRATE, &KEYFRAME];
/// NVIDIA NVENC (AV1, HEVC, H.264).
const NVENC: [&OptionSpec; 13] = [
    &BITRATE,
    &MAXRATE,
    &KEYFRAME,
    &BFRAMES,
    &REFS,
    &NV_LOOKAHEAD,
    &NV_BREF,
    &NV_TUNE,
    &NV_MULTIPASS,
    &NV_GPU,
    &NV_SPATIAL_AQ,
    &NV_TEMPORAL_AQ,
    &NV_AQ_STRENGTH,
];
/// Intel Quick Sync (AV1, HEVC, H.264).
const QSV: [&OptionSpec; 6] = [
    &BITRATE,
    &MAXRATE,
    &KEYFRAME,
    &BFRAMES,
    &REFS,
    &QSV_LOOKAHEAD,
];
/// AMD AMF and VAAPI with B-frames (AV1, H.264, and VAAPI HEVC).
const RATE_BFRAMES: [&OptionSpec; 4] = [&BITRATE, &MAXRATE, &KEYFRAME, &BFRAMES];
/// Rate control with a peak rate and keyframes only.
const RATE_PEAK: [&OptionSpec; 3] = [&BITRATE, &MAXRATE, &KEYFRAME];
/// SVT-AV1 (software).
const SVT: [&OptionSpec; 9] = [
    &BITRATE,
    &KEYFRAME,
    &SVT_LOOKAHEAD,
    &SVT_AQ,
    &SVT_TUNE,
    &FILM_GRAIN,
    &FILM_GRAIN_DENOISE,
    &SHARPNESS,
    &TILE_COLUMNS,
];
/// libx265 (HEVC) and libx264 (H.264), with their own profile list.
const X265: [&OptionSpec; 5] = [&BITRATE, &MAXRATE, &KEYFRAME, &X26_TUNE, &X265_PROFILE];
const X264: [&OptionSpec; 5] = [&BITRATE, &MAXRATE, &KEYFRAME, &X26_TUNE, &X264_PROFILE];
/// libvpx VP9 (software).
const VP9: [&OptionSpec; 5] = [
    &BITRATE,
    &KEYFRAME,
    &VP9_DEADLINE,
    &VP9_ROW_MT,
    &VP9_ALT_REF,
];

/// The options `codec` offers, in the order the window and the command line
/// list them.
pub fn options_of(codec: VideoCodec) -> &'static [&'static OptionSpec] {
    use VideoCodec as C;
    match codec {
        C::Av1Nvenc | C::HevcNvenc | C::H264Nvenc => &NVENC,
        C::Av1Qsv | C::HevcQsv | C::H264Qsv => &QSV,
        C::Av1Amf | C::H264Amf | C::Av1Vaapi | C::HevcVaapi | C::H264Vaapi => &RATE_BFRAMES,
        C::HevcAmf | C::Vp9Vaapi => &RATE_PEAK,
        C::Av1Mf
        | C::HevcMf
        | C::H264Mf
        | C::HevcVideotoolbox
        | C::H264Videotoolbox
        | C::Vp9Qsv => &RATE,
        C::SvtAv1 => &SVT,
        C::X265 => &X265,
        C::X264 => &X264,
        C::Vp9 => &VP9,
        C::Ffv1 => &[],
    }
}

/// The option with this id for `codec`, if the encoder offers it.
pub fn option_of(codec: VideoCodec, id: &str) -> Option<&'static OptionSpec> {
    options_of(codec).iter().copied().find(|o| o.id == id)
}
