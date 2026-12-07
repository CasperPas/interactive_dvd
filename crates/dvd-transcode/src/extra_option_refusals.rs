//! Which extra ffmpeg options (plain flags, not dictionary keys) are refused,
//! by name. Short names are matched exactly; longer ones by a part of the
//! name, so aliases (`keyint_min`, `gop_size`, `forced_idr`, `highbitdepth`)
//! are caught without a list of every spelling. The table was checked against
//! every option ffmpeg lists for the encoders InterDVD uses (the bundled
//! FFmpeg 9.1 lists, the GPL build's libx264 and libx265 lists, and the option
//! tables of the other encoders in the FFmpeg 9.1 sources). Options that only
//! tune the picture or the speed are not refused.
//!
//! Dictionary options are not handled here: see
//! [`crate::encoder_param_allow_list`].

/// Options ffmpeg accepts for every encoder without listing them in
/// `-h encoder=`. Only these may be used that way; a name the encoder lists
/// is accepted too.
pub const GENERIC_OPTIONS: [&str; 3] = ["bf", "refs", "threads"];

/// Names as compared: lower case, `-` and `_` the same.
pub fn normalize(name: &str) -> String {
    name.to_ascii_lowercase().replace('-', "_")
}

const KEYFRAMES: &str = "it changes where the keyframes go";
const FRAME_TIMING: &str = "it changes the frame timing";
const FRAME_SIZE: &str = "it changes the frame or buffer size";
const PIXELS: &str = "it sets the pixel format, which InterDVD sets";
const BIT_DEPTH: &str = "it sets the bit depth, which InterDVD sets";
const COLOUR: &str = "it sets colour or HDR metadata, which InterDVD does not allow";
const RATE: &str = "it changes rate control, which InterDVD sets";
const QUALITY: &str = "it changes the quality, which InterDVD sets";
const SPEED: &str = "it sets the speed, which InterDVD sets";
const PROFILE: &str = "it sets the profile, which follows the bit depth";
const FILES: &str = "it reads or writes files";
const PASS_LOGS: &str = "it reads or writes pass logs";
const STATS: &str = "it reads or writes statistics files";
const CODEC_FLAGS: &str = "it sets generic codec flags, which can change the GOP or the picture";

/// Whole names refused, with the reason.
const EXACT: &[(&str, &str)] = &[
    ("c", "it sets the codec, which InterDVD sets"),
    ("codec", "it sets the codec, which InterDVD sets"),
    ("i", "it names an input"),
    ("f", "it sets the output format"),
    ("y", "it changes how files are overwritten"),
    ("n", "it changes how files are overwritten"),
    ("map", "it changes which streams are encoded"),
    ("vf", "it adds a filter, which InterDVD sets"),
    ("filter", "it adds a filter, which InterDVD sets"),
    ("filter_complex", "it adds a filter, which InterDVD sets"),
    ("r", FRAME_TIMING),
    ("s", "it changes the frame size"),
    ("fps", FRAME_TIMING),
    ("vsync", FRAME_TIMING),
    ("fps_mode", FRAME_TIMING),
    ("sar", FRAME_SIZE),
    ("dar", FRAME_SIZE),
    ("range", COLOUR),
    ("s12m_tc", FRAME_TIMING),
    ("g", KEYFRAMES),
    ("b", RATE),
    ("bit_rate", RATE),
    ("q", RATE),
    ("qmin", RATE),
    ("qmax", RATE),
    ("qscale", RATE),
    ("tbr", RATE),
    ("rc", RATE),
    ("usage", RATE),
    ("scenario", RATE),
    ("lossless", QUALITY),
    ("quality", QUALITY),
    ("deadline", QUALITY),
    ("preset", SPEED),
    ("speed", SPEED),
    ("cpu_used", SPEED),
    ("flags", CODEC_FLAGS),
    ("flags2", CODEC_FLAGS),
    ("ldkfs", KEYFRAMES),
    ("preanalysis", KEYFRAMES),
    ("dolbyvision", COLOUR),
    ("rgb_mode", COLOUR),
    (
        "x264opts",
        "it is an unchecked string of x264 options; use x264-params",
    ),
    ("scaling_list", FILES),
    ("dhdr10_info", FILES),
    ("fgs_table", FILES),
];

/// Parts of a name, checked in order: the first part found gives the reason.
/// Specific parts come before general ones (`frame_rate` is frame timing,
/// before `rate` is rate control).
const PARTS: &[(&str, &str)] = &[
    // Keyframes and GOP structure.
    ("keyint", KEYFRAMES),
    ("gop", KEYFRAMES),
    ("idr", KEYFRAMES),
    ("force_key", KEYFRAMES),
    ("keyframe", KEYFRAMES),
    ("scenecut", KEYFRAMES),
    ("scene", KEYFRAMES),
    ("scd", KEYFRAMES),
    ("sc_threshold", KEYFRAMES),
    ("intra", KEYFRAMES),
    ("refresh", KEYFRAMES),
    ("int_ref", KEYFRAMES),
    ("open_gop", "it makes open GOPs, which cannot start a cell"),
    ("recovery", KEYFRAMES),
    ("gf_interval", KEYFRAMES),
    ("split_encode", KEYFRAMES),
    (
        "bluray",
        "it sets Blu-ray rules, which change the GOP and the rate",
    ),
    // Frame timing and pixel format.
    ("frame_rate", FRAME_TIMING),
    ("time_base", FRAME_TIMING),
    ("timebase", FRAME_TIMING),
    ("timing", FRAME_TIMING),
    ("timecode", FRAME_TIMING),
    ("pix_fmt", PIXELS),
    ("pixel_format", PIXELS),
    ("bitdepth", BIT_DEPTH),
    ("bit_depth", BIT_DEPTH),
    ("bits_per", BIT_DEPTH),
    // Colour and HDR metadata.
    ("colo", COLOUR),
    ("primar", COLOUR),
    ("trc", COLOUR),
    ("transfer", COLOUR),
    ("chroma_sample", COLOUR),
    ("chromaloc", COLOUR),
    ("dolby", COLOUR),
    ("hdr", COLOUR),
    ("rgb", COLOUR),
    // Frame and buffer size.
    ("aspect", FRAME_SIZE),
    ("size", FRAME_SIZE),
    ("width", FRAME_SIZE),
    ("height", FRAME_SIZE),
    // Files.
    ("qpfile", "it reads a file of frame types"),
    ("csv", "it writes a log file"),
    ("logfile", "it writes files"),
    ("dump", "it writes files"),
    ("recon", "it writes files"),
    ("analysis", "it reads or writes analysis files"),
    ("plugin", "it loads a plugin file"),
    // Pass logs (two-pass rate control).
    ("fastfirstpass", RATE),
    ("multipass", RATE),
    ("2pass", RATE),
    ("pass", PASS_LOGS),
    // Rate control.
    ("static_thresh", RATE),
    ("skip_frame", RATE),
    ("stat", STATS),
    ("drop", RATE),
    ("shoot", RATE),
    ("qp", RATE),
    ("crf", RATE),
    ("rc_init", RATE),
    ("rc_buffer", RATE),
    ("vbv", RATE),
    ("hrd", RATE),
    ("filler", RATE),
    ("preencode", RATE),
    ("avbr", RATE),
    ("brc", RATE),
    ("cbr", RATE),
    ("mbtree", RATE),
    ("cplx", RATE),
    ("complexity", RATE),
    ("qcomp", RATE),
    ("qblur", RATE),
    ("qdiff", RATE),
    ("qsquish", RATE),
    ("ratetol", RATE),
    ("adaptive", RATE),
    ("latency", RATE),
    ("lag_in", RATE),
    ("ahead", RATE),
    ("bitrate", RATE),
    ("rate", RATE),
    // Quality.
    ("quality", QUALITY),
    ("qtable", QUALITY),
    ("chromaoffset", QUALITY),
    ("deadzone", QUALITY),
    // Profile.
    ("profile", PROFILE),
    // Bit depth, the last so the colour and size parts above come first.
    ("highbitdepth", BIT_DEPTH),
];

/// Why an option of this normalized name is refused, `None` when it is not.
pub fn refusal_reason(norm: &str) -> Option<&'static str> {
    if let Some((_, why)) = EXACT.iter().find(|(name, _)| *name == norm) {
        return Some(why);
    }
    // "profile" holds "file" but names an encoder profile.
    if norm.replace("profile", "").contains("file") {
        return Some(FILES);
    }
    PARTS
        .iter()
        .find(|(part, _)| norm.contains(part))
        .map(|(_, why)| *why)
}
