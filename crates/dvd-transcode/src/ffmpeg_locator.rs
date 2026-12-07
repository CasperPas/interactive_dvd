//! Finding ffmpeg and ffprobe and checking what they can do: version,
//! encoders, and the demuxers/muxers the pipeline relies on.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Result, TranscodeError};

/// Oldest release whose CLI has every option used here (`-fps_mode`).
const MIN_MAJOR_VERSION: u32 = 6;
/// Git snapshot builds report a date instead of a release; this year or later is accepted.
const MIN_SNAPSHOT_YEAR: u32 = 2023;
/// Formats the pipeline cannot work without.
const NEEDED_DEMUXERS: [&str; 4] = ["concat", "mpeg", "matroska", "vobsub"];
const NEEDED_MUXERS: [&str; 2] = ["matroska", "ffmetadata"];

/// A usable ffmpeg/ffprobe pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// Version as printed (`7.1`, `2024-10-10-git-...`).
    pub version: String,
    /// Encoder names listed by `ffmpeg -encoders`.
    pub encoders: BTreeSet<String>,
}

impl FfmpegTools {
    /// Finds the tools in `dir_or_file` (the ffmpeg binary or its folder),
    /// or on `PATH` when `None`, and checks version and formats.
    pub fn locate(dir_or_file: Option<&Path>) -> Result<Self> {
        let exe = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let (ffmpeg, ffprobe) = match dir_or_file {
            Some(p) if p.is_dir() => (p.join(exe("ffmpeg")), p.join(exe("ffprobe"))),
            Some(p) => {
                let dir = p.parent().unwrap_or(Path::new("."));
                (p.to_path_buf(), dir.join(exe("ffprobe")))
            }
            None => {
                let dir = find_tool_folder(&exe("ffmpeg"), &exe("ffprobe"), &search_dirs())?;
                (dir.join(exe("ffmpeg")), dir.join(exe("ffprobe")))
            }
        };
        let version_text = run_text(&ffmpeg, &["-hide_banner", "-version"])?;
        let version = parse_version(&version_text).ok_or_else(|| {
            TranscodeError::Tools(format!("cannot read the version of {}", ffmpeg.display()))
        })?;
        if !version_supported(&version) {
            return Err(TranscodeError::Tools(format!(
                "ffmpeg {version} is too old; version {MIN_MAJOR_VERSION} or newer is needed"
            )));
        }
        run_text(&ffprobe, &["-hide_banner", "-version"])?;
        let encoders = parse_codec_list(&run_text(&ffmpeg, &["-hide_banner", "-encoders"])?);
        let demuxers = parse_format_list(&run_text(&ffmpeg, &["-hide_banner", "-demuxers"])?);
        let muxers = parse_format_list(&run_text(&ffmpeg, &["-hide_banner", "-muxers"])?);
        let missing: Vec<String> = NEEDED_DEMUXERS
            .iter()
            .filter(|d| !demuxers.contains(**d))
            .map(|d| format!("demuxer {d}"))
            .chain(
                NEEDED_MUXERS
                    .iter()
                    .filter(|m| !muxers.contains(**m))
                    .map(|m| format!("muxer {m}")),
            )
            .collect();
        if !missing.is_empty() {
            return Err(TranscodeError::Tools(format!(
                "{} lacks {}",
                ffmpeg.display(),
                missing.join(", ")
            )));
        }
        Ok(Self {
            ffmpeg,
            ffprobe,
            version,
            encoders,
        })
    }

    /// True when ffmpeg lists `encoder` and, for hardware encoders, a
    /// one-frame test encode succeeds (a listed NVENC/QSV/AMF encoder may
    /// have no device behind it).
    pub fn encoder_usable(&self, encoder: &str) -> bool {
        if !self.encoders.contains(encoder) {
            return false;
        }
        if !is_hardware_encoder(encoder) {
            return true;
        }
        // The probe must use the same quality flag as a real encode: ffmpeg on
        // Intel Macs rejects VideoToolbox with `-q:v`, so a probe without the
        // flag would pass where the real encode fails.
        let mut probe = Command::new(&self.ffmpeg);
        probe
            .args(["-v", "error", "-f", "lavfi", "-i", "color=s=320x240:d=0.2"])
            .args(["-frames:v", "1", "-c:v", encoder]);
        if encoder == "hevc_videotoolbox" {
            let quality = crate::ffmpeg_command::videotoolbox_quality(24).to_string();
            probe.args(["-q:v", &quality]);
        }
        probe
            .args(["-f", "null", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
}

/// True for encoders that need a GPU or other device.
pub fn is_hardware_encoder(name: &str) -> bool {
    [
        "_nvenc",
        "_qsv",
        "_amf",
        "_vaapi",
        "_mf",
        "_d3d12va",
        "_vulkan",
        "_videotoolbox",
    ]
    .iter()
    .any(|s| name.ends_with(s))
}

/// Folders searched after `PATH`. A Finder-started app gets only the system
/// folders in `PATH`, so Homebrew's folders are tried on macOS as well.
const MACOS_EXTRA_DIRS: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

/// The folders to search: every `PATH` entry, then the macOS fallbacks.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .collect();
    if cfg!(target_os = "macos") {
        dirs.extend(MACOS_EXTRA_DIRS.iter().map(PathBuf::from));
    }
    dirs
}

/// The first folder in `dirs` holding both `ffmpeg_exe` and `ffprobe_exe`.
/// The two must come from the same folder, so a folder with only one of
/// them is skipped.
fn find_tool_folder(ffmpeg_exe: &str, ffprobe_exe: &str, dirs: &[PathBuf]) -> Result<PathBuf> {
    dirs.iter()
        .find(|dir| dir.join(ffmpeg_exe).is_file() && dir.join(ffprobe_exe).is_file())
        .cloned()
        .ok_or_else(|| TranscodeError::Tools(not_found_message(ffmpeg_exe, ffprobe_exe)))
}

/// Text for the case where no folder holds both tools.
fn not_found_message(ffmpeg_exe: &str, ffprobe_exe: &str) -> String {
    if cfg!(target_os = "macos") {
        format!(
            "{ffmpeg_exe} and {ffprobe_exe} not found together on PATH or in Homebrew's folders; \
             install ffmpeg with `brew install ffmpeg` or give its location with --ffmpeg"
        )
    } else {
        format!(
            "{ffmpeg_exe} and {ffprobe_exe} not found together on PATH; \
             install ffmpeg or give its location with --ffmpeg"
        )
    }
}

fn run_text(program: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| TranscodeError::Tools(format!("cannot run {}: {e}", program.display())))?;
    if !out.status.success() {
        return Err(TranscodeError::Tools(format!(
            "{} {} exited with {}",
            program.display(),
            args.join(" "),
            out.status
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The word after `ffmpeg version` on the first line.
pub fn parse_version(text: &str) -> Option<String> {
    let line = text.lines().next()?;
    let rest = line.split("version").nth(1)?;
    rest.split_whitespace().next().map(str::to_owned)
}

/// Release `N.x` with `N >= 6`, or a snapshot dated 2023 or later
/// (`2024-10-10-git-...`, `N-112345-g...` counts as a snapshot of `N`).
pub fn version_supported(version: &str) -> bool {
    let v = version.trim_start_matches(|c: char| !c.is_ascii_digit());
    let lead: String = v.chars().take_while(char::is_ascii_digit).collect();
    match lead.parse::<u32>() {
        Ok(year) if lead.len() == 4 => year >= MIN_SNAPSHOT_YEAR,
        Ok(major) => major >= MIN_MAJOR_VERSION,
        Err(_) => false,
    }
}

/// Names from `-encoders` output: lines ` V....D name  description`
/// after the `------` separator.
pub fn parse_codec_list(text: &str) -> BTreeSet<String> {
    text.lines()
        .skip_while(|l| !l.trim_start().starts_with("---"))
        .skip(1)
        .filter_map(|l| l.split_whitespace().nth(1).map(str::to_owned))
        .collect()
}

/// Names from `-muxers`/`-demuxers` output: lines ` DE name  description`
/// after the `--` separator; comma-separated aliases are split.
pub fn parse_format_list(text: &str) -> BTreeSet<String> {
    text.lines()
        .skip_while(|l| !l.trim_start().starts_with("--"))
        .skip(1)
        .filter_map(|l| l.split_whitespace().nth(1))
        .flat_map(|names| names.split(',').map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("idvd-locator-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_the_first_folder_holding_both_tools() {
        let empty = temp_dir("empty");
        let both = temp_dir("both");
        std::fs::write(both.join("ffmpeg"), b"").unwrap();
        std::fs::write(both.join("ffprobe"), b"").unwrap();
        let found = find_tool_folder("ffmpeg", "ffprobe", &[empty.clone(), both.clone()]);
        assert_eq!(found.unwrap(), both);
    }

    #[test]
    fn skips_a_folder_holding_only_one_tool() {
        let only_ffmpeg = temp_dir("only-ffmpeg");
        let only_ffprobe = temp_dir("only-ffprobe");
        let both = temp_dir("both-split");
        std::fs::write(only_ffmpeg.join("ffmpeg"), b"").unwrap();
        std::fs::write(only_ffprobe.join("ffprobe"), b"").unwrap();
        std::fs::write(both.join("ffmpeg"), b"").unwrap();
        std::fs::write(both.join("ffprobe"), b"").unwrap();
        let dirs = [only_ffmpeg, only_ffprobe, both.clone()];
        assert_eq!(find_tool_folder("ffmpeg", "ffprobe", &dirs).unwrap(), both);
    }

    #[test]
    fn reports_not_found_when_no_folder_holds_both() {
        let one = temp_dir("lonely");
        std::fs::write(one.join("ffmpeg"), b"").unwrap();
        let err = find_tool_folder("ffmpeg", "ffprobe", &[one]).unwrap_err();
        assert!(err.to_string().contains("ffprobe not found together"));
    }

    #[test]
    fn search_dirs_put_path_before_homebrew_folders() {
        let dirs = search_dirs();
        if cfg!(target_os = "macos") {
            assert_eq!(dirs.last().unwrap(), &PathBuf::from("/opt/local/bin"));
            assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
        }
    }
}
