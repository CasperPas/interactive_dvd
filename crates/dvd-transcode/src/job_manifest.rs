//! Manifest, attachments and the final mux of a pack.
//!
//! Order: build the sector map record (measured timeline, button sets,
//! placements), derive chapters from it, mux the track headers alone to
//! read back the track numbers, finish and validate the manifest, then mux
//! everything with the four attachments.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use dvd_core::manifest::{
    ButtonSet, DomainTracks, FORMAT_VERSION, Manifest, StructureOptions, TimelineRange,
    ValidationContext, VideoInfo, validate,
};
use dvd_parser::Disc;
use dvd_parser::model::TvStandard;
use dvd_parser::source::DvdSource;

use crate::chapters::{ffmetadata, title_chapters};
use crate::error::{Result, TranscodeError, io_err, read_json, write_atomic, write_json};
use crate::extract::{SectorMap, SegmentRecord};
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_ffmpeg;
use crate::frame_geometry::FrameGeometry;
use crate::ifo_archive::{read_stored_zip, write_ifo_zip};
use crate::job_events::CancelToken;
use crate::job_tracks::{BuiltTracks, MUX_DIR};
use crate::matroska_mux::{Attachment, MuxPlan, TrackKind, mux_args};
use crate::pack_record::{PackRecord, PackedCell, manifest_from_record, manifest_json};
use crate::track_readback::read_track_numbers;

/// What the manifest step needs.
#[derive(Debug, Clone, Copy)]
pub struct ManifestInputs<'a> {
    pub tools: &'a FfmpegTools,
    pub work: &'a Path,
    pub source: &'a dyn DvdSource,
    pub disc: &'a Disc,
    pub structure: &'a StructureOptions,
    /// Every extracted segment record (button sets of all cells).
    pub records: &'a [SegmentRecord],
    pub timeline: &'a BTreeMap<String, TimelineRange>,
    pub geometry: &'a FrameGeometry,
    pub tracks: &'a BuiltTracks,
    pub source_title: &'a str,
    pub cancel: &'a CancelToken,
}

/// The finished manifest and the plan of the final mux.
#[derive(Debug, Clone)]
pub struct PreparedMux {
    pub manifest: Manifest,
    pub plan: MuxPlan,
    pub chapters: usize,
}

/// Writes every mux input and returns the validated manifest.
pub fn prepare_mux(i: &ManifestInputs<'_>) -> Result<PreparedMux> {
    let mux = i.work.join(MUX_DIR);
    std::fs::create_dir_all(&mux).map_err(io_err(&mux))?;
    let mut record = base_record(i)?;
    let draft = manifest_from_record(i.disc, &record)?;
    let chapters = title_chapters(&draft);
    write_atomic(
        &mux.join("metadata.txt"),
        ffmetadata(i.source_title, &chapters).as_bytes(),
    )?;
    write_ifo_zip(
        i.source,
        i.disc.title_sets.len() as u8,
        &mux.join("ifo.zip"),
    )?;
    let plan = MuxPlan {
        video: format!("{MUX_DIR}/video.mkv"),
        tracks: i.tracks.tracks.clone(),
        metadata: format!("{MUX_DIR}/metadata.txt"),
        attachments: [
            (
                "manifest.json",
                "application/json",
                format!("{MUX_DIR}/manifest.json"),
            ),
            ("overlays.zip", "application/zip", "overlays.zip".to_owned()),
            ("ifo.zip", "application/zip", format!("{MUX_DIR}/ifo.zip")),
            (
                "sector-map.json",
                "application/json",
                format!("{MUX_DIR}/sector-map.json"),
            ),
        ]
        .into_iter()
        .map(|(name, mime, path)| Attachment {
            path,
            filename: name.to_owned(),
            mimetype: mime.to_owned(),
        })
        .collect(),
    };
    let probe = format!("{MUX_DIR}/track-headers.mkv");
    let args = mux_args(&plan, &probe, true);
    run_ffmpeg(&i.tools.ffmpeg, &args, i.work, i.cancel, &mut |_| {})?;
    let numbers = read_track_numbers(i.tools, i.work, Path::new(&probe), i.cancel)?;
    record.video.track = numbers.video;
    for t in &plan.tracks {
        let number = *numbers
            .tagged
            .get(&t.tag())
            .ok_or_else(|| TranscodeError::Probe {
                file: probe.clone(),
                message: format!("track {} not found", t.tag()),
            })?;
        let entry = record
            .tracks
            .entry(t.domain.clone())
            .or_insert_with(DomainTracks::default);
        match t.kind {
            TrackKind::Audio => entry.audio.insert(t.stream, number),
            TrackKind::Subtitle => entry.subpicture.insert(t.stream, number),
        };
    }
    let manifest = manifest_from_record(i.disc, &record)?;
    let overlay_bytes =
        std::fs::read(i.work.join("overlays.zip")).map_err(io_err(&i.work.join("overlays.zip")))?;
    let overlay_names: BTreeSet<String> = read_stored_zip(&overlay_bytes)
        .map(|z| z.into_keys().collect())
        .unwrap_or_default();
    let issues = validate(
        &manifest,
        &ValidationContext {
            overlay_names: Some(&overlay_names),
            track_numbers: Some(&numbers.all),
        },
    );
    if !issues.is_empty() {
        return Err(TranscodeError::Validation(issues));
    }
    write_atomic(&mux.join("manifest.json"), &manifest_json(&manifest)?)?;
    write_json(&mux.join("sector-map.json"), &record)?;
    Ok(PreparedMux {
        manifest,
        plan,
        chapters: chapters.len(),
    })
}

/// The record without track numbers.
fn base_record(i: &ManifestInputs<'_>) -> Result<PackRecord> {
    let sectors: SectorMap = read_json(&i.work.join("sector-map.json"))?;
    let mut sets: BTreeMap<&str, Vec<ButtonSet>> = BTreeMap::new();
    for r in i.records {
        for b in &r.button_sets {
            sets.entry(b.set.cell_ref.as_str())
                .or_default()
                .push(b.set.clone());
        }
    }
    let cells = sectors
        .into_iter()
        .map(|(key, entry)| {
            let cell = PackedCell {
                timeline: i.timeline.get(&key).copied(),
                button_sets: sets.get(key.as_str()).cloned().unwrap_or_default(),
                sectors: entry,
            };
            (key, cell)
        })
        .collect();
    let standard = match i
        .disc
        .title_sets
        .first()
        .map(|v| v.title_streams.video.standard)
    {
        Some(TvStandard::Pal) => "PAL",
        _ => "NTSC",
    };
    Ok(PackRecord {
        format_version: FORMAT_VERSION.to_owned(),
        structure: i.structure.clone(),
        video: VideoInfo {
            track: 0,
            storage: i.geometry.output,
            dar: i.geometry.dar().to_owned(),
            standard: standard.to_owned(),
        },
        tracks: BTreeMap::new(),
        overlays: i.geometry.placements.clone(),
        cells,
    })
}
