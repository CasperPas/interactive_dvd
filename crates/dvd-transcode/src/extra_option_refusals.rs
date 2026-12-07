//! Which extra ffmpeg options are refused, by name pattern. Matched by parts
//! of the name, so aliases (`keyint`, `min-keyint`, `forced_idr`) are caught
//! without a list of every spelling, and a new option that matches a pattern
//! is refused by default.

/// Options ffmpeg accepts for every encoder without listing them in
/// `-h encoder=`. Only these may be used that way; a name the encoder lists
/// is accepted too.
pub const GENERIC_OPTIONS: [&str; 3] = ["bf", "refs", "threads"];

/// Names as compared: lower case, `-` and `_` the same.
pub fn normalize(name: &str) -> String {
    name.to_ascii_lowercase().replace('-', "_")
}

/// Why an option of this normalized name is refused, `None` when it is not.
pub fn refusal_reason(norm: &str) -> Option<&'static str> {
    const KEYFRAMES: &str = "it changes where the keyframes go";
    const FRAME_TIMING: &str = "it changes the frame timing";
    const PIXELS: &str = "it sets the pixel format, which InterDVD sets";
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
        ("scaling_list", "it can read a file"),
        ("dhdr10_info", "it reads a file"),
        ("fgs_table", "it reads a file"),
        (
            "x264opts",
            "it is an unchecked string of x264 options; use x264-params",
        ),
    ];
    const PARTS: &[(&str, &str)] = &[
        ("keyint", KEYFRAMES),
        ("gop", KEYFRAMES),
        ("idr", KEYFRAMES),
        ("force", KEYFRAMES),
        ("keyframe", KEYFRAMES),
        ("scenecut", KEYFRAMES),
        ("scd", KEYFRAMES),
        ("intra", KEYFRAMES),
        ("refresh", KEYFRAMES),
        ("int_ref", KEYFRAMES),
        ("open_gop", "it makes open GOPs, which cannot start a cell"),
        ("pass", "it reads or writes pass logs"),
        ("stat", "it reads or writes statistics files"),
        ("qpfile", "it reads a file of frame types"),
        ("csv", "it writes a log file"),
        ("logfile", "it writes files"),
        ("dump", "it writes files"),
        ("recon", "it writes files"),
        ("analysis", "it reads or writes analysis files"),
        ("pix_fmt", PIXELS),
        ("pixel_format", PIXELS),
        ("time_base", FRAME_TIMING),
        ("timebase", FRAME_TIMING),
        ("frame_rate", FRAME_TIMING),
    ];
    if let Some((_, why)) = EXACT.iter().find(|(name, _)| *name == norm) {
        return Some(why);
    }
    // "profile" holds "file" but names an encoder profile.
    if norm.replace("profile", "").contains("file") {
        return Some("it reads or writes files");
    }
    PARTS
        .iter()
        .find(|(part, _)| norm.contains(part))
        .map(|(_, why)| *why)
}
