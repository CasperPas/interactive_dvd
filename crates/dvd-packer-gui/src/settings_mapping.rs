//! From what the window shows to the [`PackOptions`] the CLI would build
//! for the same choices, plus the default output and work paths.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use dvd_core::manifest::StructureOptions;
use dvd_transcode::{AudioSettings, PackOptions, VideoSettings};
use serde::{Deserialize, Serialize};

/// A pack's options in a form the settings file can hold (resume after a
/// restart replays it unchanged).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobRecord {
    pub source: PathBuf,
    pub output: PathBuf,
    pub work_dir: PathBuf,
    pub ffmpeg: Option<PathBuf>,
    pub video: VideoSettings,
    pub audio: AudioSettings,
    pub structure: StructureOptions,
    pub exclude_tracks: BTreeSet<String>,
    pub jobs: usize,
}

impl From<&JobRecord> for PackOptions {
    fn from(r: &JobRecord) -> Self {
        PackOptions {
            source: r.source.clone(),
            output: r.output.clone(),
            work_dir: r.work_dir.clone(),
            ffmpeg: r.ffmpeg.clone(),
            video: r.video.clone(),
            audio: r.audio.clone(),
            structure: r.structure.clone(),
            exclude_tracks: r.exclude_tracks.clone(),
            jobs: r.jobs.max(1),
        }
    }
}

/// The choices of one pack as the window holds them.
#[derive(Debug, Clone, Copy)]
pub struct JobChoices<'a> {
    pub source: Option<&'a Path>,
    pub output: Option<&'a Path>,
    pub ffmpeg: Option<&'a Path>,
    pub video: Option<&'a VideoSettings>,
    pub audio: &'a AudioSettings,
    pub structure: &'a StructureOptions,
    pub exclude_tracks: &'a BTreeSet<String>,
    pub jobs: usize,
}

/// Builds the job, or says in plain words what is still missing.
pub fn job_record(c: &JobChoices<'_>) -> Result<JobRecord, String> {
    let source = c
        .source
        .ok_or("Open a DVD (VIDEO_TS folder or ISO image) first.")?;
    let output = c.output.ok_or("Choose where to save the .mkv file.")?;
    let video = c
        .video
        .ok_or("No video encoder is selected yet (ffmpeg is still being checked).")?;
    if output
        .extension()
        .is_none_or(|e| !e.eq_ignore_ascii_case("mkv"))
    {
        return Err("The output file must end in .mkv.".to_owned());
    }
    Ok(JobRecord {
        source: source.to_path_buf(),
        output: output.to_path_buf(),
        work_dir: work_dir_for(output),
        ffmpeg: c.ffmpeg.map(Path::to_path_buf),
        video: video.clone(),
        audio: c.audio.clone(),
        structure: c.structure.clone(),
        exclude_tracks: c.exclude_tracks.clone(),
        jobs: c.jobs.max(1),
    })
}

/// Work directory of an output: `<name>.work` beside the `.mkv`, so a
/// rerun for the same output resumes from it.
pub fn work_dir_for(output: &Path) -> PathBuf {
    let stem = output
        .file_stem()
        .map_or_else(|| "pack".into(), |s| s.to_string_lossy().into_owned());
    output.with_file_name(format!("{stem}.work"))
}

/// Default output: `<dir>/<disc name>.mkv`, the name reduced to
/// characters every file system accepts.
pub fn default_output(dir: &Path, disc_name: &str) -> PathBuf {
    let clean: String = disc_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.');
    let name = if clean.is_empty() { "dvd" } else { clean };
    dir.join(format!("{name}.mkv"))
}
