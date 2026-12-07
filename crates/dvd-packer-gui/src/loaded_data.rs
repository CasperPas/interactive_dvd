//! What the worker threads hand to the window: a parsed disc with
//! everything the tabs draw from it, and the detected ffmpeg with the
//! encoders and presets it can actually use.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dvd_parser::Disc;
use dvd_transcode::{
    AudioSettings, CancelToken, CatalogTrack, FfmpegTools, Preset, VideoCodec, VideoSettings,
    track_catalog,
};

use crate::disc_summary::DiscBadge;
use crate::first_play_choices::{FirstPlayChoice, first_play_choices};
use crate::structure_tree::{TreeSection, structure_tree};
use crate::user_messages::{ffmpeg_problem, unreadable_source};

/// A parsed disc and the views of it.
#[derive(Debug, Clone)]
pub struct LoadedDisc {
    pub path: PathBuf,
    pub disc: Disc,
    pub badge: DiscBadge,
    // Shared, so drawing a frame copies no rows.
    pub tracks: Arc<Vec<CatalogTrack>>,
    pub tree: Arc<Vec<TreeSection>>,
    pub first_play: Arc<Vec<FirstPlayChoice>>,
}

impl LoadedDisc {
    /// Parses the IFO files (blocking; run on a worker thread).
    pub fn load(path: &Path) -> Result<Self, String> {
        let disc = dvd_parser::open_and_parse(path)
            .map_err(|e| unreadable_source(path, &e.to_string()))?;
        if disc.vmg.titles.is_empty() {
            return Err(unreadable_source(path, "the disc lists no titles"));
        }
        Ok(Self {
            path: path.to_path_buf(),
            badge: DiscBadge::from_disc(&disc, path),
            tracks: Arc::new(track_catalog(&disc)),
            tree: Arc::new(structure_tree(&disc)),
            first_play: Arc::new(first_play_choices(&disc)),
            disc,
        })
    }
}

/// The detected ffmpeg and what it can do.
#[derive(Debug, Clone)]
pub struct ToolsInfo {
    pub tools: FfmpegTools,
    /// Video encoders that passed their probe, in table order.
    pub codecs: Vec<VideoCodec>,
    /// Encoders that did not pass, each with the reason (not listed, refused, timed out).
    pub unavailable: Vec<(VideoCodec, String)>,
    /// Every preset with its settings, `None` when its encoder is unusable.
    pub presets: Vec<(Preset, Option<(VideoSettings, AudioSettings)>)>,
}

impl ToolsInfo {
    /// Finds ffmpeg and probes every video encoder (blocking: each probe is a
    /// short test encode, four at a time; run on a worker thread).
    /// `cancel` stops the detection early (the window closing).
    pub fn probe(ffmpeg: Option<&Path>, cancel: &CancelToken) -> Result<Self, String> {
        let mut tools = FfmpegTools::locate(ffmpeg).map_err(|e| ffmpeg_problem(&e.to_string()))?;
        tools
            .probe_encoders(&VideoCodec::ALL, cancel)
            .map_err(|e| ffmpeg_problem(&e.to_string()))?;
        let codecs: Vec<VideoCodec> = VideoCodec::ALL
            .into_iter()
            .filter(|c| tools.encoder_usable(*c))
            .collect();
        if codecs.is_empty() {
            return Err(ffmpeg_problem(&format!(
                "ffmpeg {} has none of the video encoders InterDVD uses",
                tools.version
            )));
        }
        let unavailable = VideoCodec::ALL
            .into_iter()
            .filter(|c| !tools.encoder_usable(*c))
            .map(|c| {
                let why = tools.encoder_problem(c).unwrap_or("not checked").to_owned();
                (c, why)
            })
            .collect();
        let presets = Preset::ALL
            .into_iter()
            .map(|p| (p, p.settings(&tools)))
            .collect();
        Ok(Self {
            tools,
            codecs,
            unavailable,
            presets,
        })
    }

    /// Settings of the first usable preset (the order puts the fast
    /// hardware one first when it works).
    pub fn default_preset(&self) -> Option<(Preset, VideoSettings)> {
        [
            Preset::FastHevcHardware,
            Preset::ArchivalAv1,
            Preset::BalancedUpscale,
        ]
        .into_iter()
        .find_map(|p| {
            self.presets
                .iter()
                .find(|(q, _)| *q == p)
                .and_then(|(_, s)| s.as_ref())
                .map(|(v, _)| (p, v.clone()))
        })
    }
}
