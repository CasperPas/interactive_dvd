//! Finding ffmpeg and ffprobe and checking what they can do: version,
//! encoders, and the demuxers/muxers the pipeline relies on.
//!
//! Lookup order: the copy the user chose, then the copy bundled beside the
//! program, then `PATH`. A chosen or bundled copy that cannot start is an
//! error; the lookup never falls back to another copy.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::bundled_ffmpeg::{current_program_dir, find_bundled_folder};
use crate::encode_settings::VideoCodec;
use crate::encoder_probe::probe_codecs;
use crate::encoder_verdict::EncoderProbe;
use crate::error::{Result, TranscodeError};
use crate::ffmpeg_path_search::{find_tool_folder, search_dirs};
use crate::job_events::CancelToken;
use crate::tool_command::tool_command;

/// Oldest release whose CLI has every option used here (`-fps_mode`).
const MIN_MAJOR_VERSION: u32 = 6;
/// Git snapshot builds report a date instead of a release; this year or later is accepted.
const MIN_SNAPSHOT_YEAR: u32 = 2023;
/// Formats the pipeline cannot work without.
const NEEDED_DEMUXERS: [&str; 4] = ["concat", "mpeg", "matroska", "vobsub"];
const NEEDED_MUXERS: [&str; 2] = ["matroska", "ffmetadata"];

/// Where the located tools came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSource {
    /// Named by the user: a program or a folder.
    Chosen,
    /// Shipped beside the running program.
    Bundled,
    /// Found on `PATH` (or in Homebrew's folders on macOS).
    System,
}

/// A usable ffmpeg/ffprobe pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// Version as printed (`7.1`, `2024-10-10-git-...`).
    pub version: String,
    /// Encoder names listed by `ffmpeg -encoders`.
    pub encoders: BTreeSet<String>,
    /// Which lookup step found the pair.
    pub source: ToolSource,
    /// Encoder probe results, filled by [`FfmpegTools::probe_encoders`].
    pub probes: BTreeMap<VideoCodec, EncoderProbe>,
    /// Option names each encoder lists in `ffmpeg -h encoder=`, read by
    /// [`FfmpegTools::read_encoder_options`].
    pub help_options: BTreeMap<VideoCodec, BTreeSet<String>>,
}

impl FfmpegTools {
    /// Finds the tools in `dir_or_file` (the ffmpeg binary or its folder)
    /// when given; otherwise in the bundled folder, then on `PATH`. Checks
    /// version and formats.
    pub fn locate(dir_or_file: Option<&Path>) -> Result<Self> {
        let bundled = current_program_dir()
            .and_then(|dir| find_bundled_folder(&dir, std::env::consts::OS, &exe("ffmpeg")));
        let (ffmpeg, ffprobe, source) = choose_tools(dir_or_file, bundled, || {
            find_tool_folder(&exe("ffmpeg"), &exe("ffprobe"), &search_dirs())
        })?;
        Self::inspect(ffmpeg, ffprobe, source)
    }

    /// Runs the tools to read their version, encoders and formats.
    fn inspect(ffmpeg: PathBuf, ffprobe: PathBuf, source: ToolSource) -> Result<Self> {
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
            source,
            probes: BTreeMap::new(),
            help_options: BTreeMap::new(),
        })
    }

    /// Probes the encoders in `codecs` with real test encodes (up to four at
    /// a time, each limited in time) and keeps the results. Encoders ffmpeg
    /// does not list are recorded as not in this build, without running.
    pub fn probe_encoders(&mut self, codecs: &[VideoCodec], cancel: &CancelToken) -> Result<()> {
        let results = probe_codecs(self, codecs, cancel)?;
        self.probes.extend(results);
        Ok(())
    }

    /// Reads the option names `ffmpeg -h encoder=` lists for `codec` and
    /// keeps them. Runs a child process: call it from a worker thread.
    pub fn read_encoder_options(&mut self, codec: VideoCodec) -> Result<()> {
        let text = run_text(
            &self.ffmpeg,
            &[
                "-hide_banner",
                "-h",
                &format!("encoder={}", codec.encoder()),
            ],
        )?;
        self.help_options
            .insert(codec, parse_encoder_help_names(&text));
        Ok(())
    }

    /// The option names read by [`Self::read_encoder_options`], if it ran.
    pub fn encoder_option_names(&self, codec: VideoCodec) -> Option<&BTreeSet<String>> {
        self.help_options.get(&codec)
    }

    /// The probe result of `codec`, when it has been probed.
    pub fn encoder_probe(&self, codec: VideoCodec) -> Option<&EncoderProbe> {
        self.probes.get(&codec)
    }

    /// True when `codec` can encode 8-bit video here. A probed encoder counts
    /// by its probe; an unprobed software encoder counts when ffmpeg lists it;
    /// an unprobed hardware encoder does not count.
    pub fn encoder_usable(&self, codec: VideoCodec) -> bool {
        match self.encoder_probe(codec) {
            Some(probe) => probe.eight_bit.is_usable(),
            None => !codec.is_hardware() && self.encoders.contains(codec.encoder()),
        }
    }

    /// True when `codec` can encode 10-bit video here: the same rules as
    /// [`Self::encoder_usable`], and the encoder must have a 10-bit output.
    pub fn ten_bit_usable(&self, codec: VideoCodec) -> bool {
        match self.encoder_probe(codec) {
            Some(probe) => probe.ten_bit.is_usable(),
            None => {
                !codec.is_hardware()
                    && codec.spec().supports(true)
                    && self.encoders.contains(codec.encoder())
            }
        }
    }

    /// Why `codec` cannot be used at 8 bits, for messages; `None` when it can
    /// or when it has not been probed.
    pub fn encoder_problem(&self, codec: VideoCodec) -> Option<&str> {
        self.encoder_probe(codec)?.eight_bit.reason()
    }
}

/// `name` with the platform's executable suffix.
fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The ffmpeg and ffprobe paths and where they come from: the explicit
/// choice, else the bundled folder, else the system search. `system` runs
/// only when the first two give nothing.
fn choose_tools(
    explicit: Option<&Path>,
    bundled: Option<PathBuf>,
    system: impl FnOnce() -> Result<PathBuf>,
) -> Result<(PathBuf, PathBuf, ToolSource)> {
    if let Some(p) = explicit {
        let (ffmpeg, ffprobe) = if p.is_dir() {
            (p.join(exe("ffmpeg")), p.join(exe("ffprobe")))
        } else {
            let dir = p.parent().unwrap_or(Path::new("."));
            (p.to_path_buf(), dir.join(exe("ffprobe")))
        };
        return Ok((ffmpeg, ffprobe, ToolSource::Chosen));
    }
    if let Some(dir) = bundled {
        return Ok((
            dir.join(exe("ffmpeg")),
            dir.join(exe("ffprobe")),
            ToolSource::Bundled,
        ));
    }
    let dir = system()?;
    Ok((
        dir.join(exe("ffmpeg")),
        dir.join(exe("ffprobe")),
        ToolSource::System,
    ))
}

fn run_text(program: &Path, args: &[&str]) -> Result<String> {
    let out = tool_command(program)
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

/// Option names from `ffmpeg -h encoder=NAME`: the lines that start with
/// `  -name` (two spaces, a dash). Choice values and descriptions are skipped.
pub fn parse_encoder_help_names(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("  -"))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    fn no_system_search() -> Result<PathBuf> {
        panic!("the system search must not run when a copy is chosen or bundled")
    }

    #[test]
    fn a_chosen_program_wins_over_the_bundled_copy() {
        let chosen = Path::new("no-such-folder/my-ffmpeg");
        let (ffmpeg, ffprobe, source) = choose_tools(
            Some(chosen),
            Some(PathBuf::from("bundle")),
            no_system_search,
        )
        .unwrap();
        assert_eq!(ffmpeg, chosen);
        assert_eq!(ffprobe, Path::new("no-such-folder").join(exe("ffprobe")));
        assert_eq!(source, ToolSource::Chosen);
    }

    #[test]
    fn the_bundled_copy_wins_over_the_system_search() {
        let (ffmpeg, ffprobe, source) =
            choose_tools(None, Some(PathBuf::from("bundle")), no_system_search).unwrap();
        assert_eq!(ffmpeg, Path::new("bundle").join(exe("ffmpeg")));
        assert_eq!(ffprobe, Path::new("bundle").join(exe("ffprobe")));
        assert_eq!(source, ToolSource::Bundled);
    }

    #[test]
    fn the_system_search_runs_only_without_a_bundled_copy() {
        let (ffmpeg, _, source) =
            choose_tools(None, None, || Ok(PathBuf::from("/usr/bin"))).unwrap();
        assert_eq!(ffmpeg, Path::new("/usr/bin").join(exe("ffmpeg")));
        assert_eq!(source, ToolSource::System);
    }

    #[test]
    fn a_missing_system_copy_is_an_error() {
        let err = choose_tools(None, None, || {
            Err(TranscodeError::Tools("not found".into()))
        })
        .unwrap_err();
        assert!(err.to_string().contains("not found"));
    }

    #[test]
    fn a_bundled_copy_that_cannot_start_is_named_in_the_error() {
        let broken =
            std::env::temp_dir().join(format!("idvd-no-such-bundle-{}/ffmpeg", std::process::id()));
        let err = FfmpegTools::inspect(
            broken.clone(),
            broken.with_file_name("ffprobe"),
            ToolSource::Bundled,
        )
        .unwrap_err();
        assert!(
            err.to_string().contains(&broken.display().to_string()),
            "{err}"
        );
    }

    #[test]
    fn parse_codec_list_reads_names_after_the_separator() {
        let text =
            "Encoders:\n V..... = Video\n ------\n V....D libx265   x265\n A....D aac  AAC\n";
        let names = parse_codec_list(text);
        assert!(names.contains("libx265") && names.contains("aac"));
    }
}
