//! Manifest track numbers to mpv track ids.
//!
//! The manifest stores Matroska TrackNumbers per domain and physical
//! stream. Under mpv's own Matroska demuxer `track-list[].src-id` is the
//! TrackNumber; under the libavformat demuxer `src-id` is 0 and
//! `ff-index` is the TrackEntry position in the file, for which the
//! container probe supplies the TrackNumber. A non-zero `src-id` is used
//! as is, else `ff-index` is mapped through the entry order.

use std::collections::HashMap;

use dvd_core::manifest::Manifest;
use dvd_core::vm::StreamSelection;
use serde::Deserialize;

/// Kind of an mpv track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackKind {
    Video,
    Audio,
    Sub,
}

#[derive(Debug, Deserialize)]
struct MpvTrack {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "src-id")]
    src_id: Option<u32>,
    #[serde(rename = "ff-index")]
    ff_index: Option<usize>,
}

/// mpv ids to select for one domain and stream selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackChoice {
    /// `aid`; `None` means no audio.
    pub audio: Option<i64>,
    /// `sid`; `None` means no subtitles.
    pub sub: Option<i64>,
    /// Show only forced subtitle events (SPRM 2 display flag off in a title).
    pub forced_only: bool,
}

/// Lookup from (kind, TrackNumber) to mpv track id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackSelector {
    ids: HashMap<(TrackKind, u32), i64>,
}

impl TrackSelector {
    /// Builds the lookup from mpv's `track-list` property as JSON and the
    /// file's TrackNumbers in TrackEntry order.
    pub fn from_track_list(json: &str, track_numbers: &[u32]) -> Result<Self, serde_json::Error> {
        let tracks: Vec<MpvTrack> = serde_json::from_str(json)?;
        let ids = tracks
            .into_iter()
            .filter_map(|t| {
                let kind = match t.kind.as_str() {
                    "video" => TrackKind::Video,
                    "audio" => TrackKind::Audio,
                    "sub" => TrackKind::Sub,
                    _ => return None,
                };
                let number = match t.src_id {
                    Some(n) if n > 0 => n,
                    _ => *track_numbers.get(t.ff_index?)?,
                };
                Some(((kind, number), t.id))
            })
            .collect();
        Ok(Self { ids })
    }

    /// mpv id of TrackNumber `number` of `kind`.
    pub fn id(&self, kind: TrackKind, number: u32) -> Option<i64> {
        self.ids.get(&(kind, number)).copied()
    }

    /// mpv id of the manifest's video track.
    pub fn video(&self, manifest: &Manifest) -> Option<i64> {
        self.id(TrackKind::Video, manifest.video.as_ref()?.track)
    }

    /// Tracks for `selection` (physical streams) in domain `domain`.
    pub fn choose(
        &self,
        manifest: &Manifest,
        domain: &str,
        selection: &StreamSelection,
    ) -> TrackChoice {
        let tracks = manifest.tracks.get(domain);
        let audio = selection
            .audio
            .and_then(|p| tracks?.audio.get(&p))
            .and_then(|&n| self.id(TrackKind::Audio, n));
        let sub = selection
            .subpicture
            .and_then(|p| tracks?.subpicture.get(&p))
            .and_then(|&n| self.id(TrackKind::Sub, n));
        TrackChoice {
            audio,
            sub,
            forced_only: !selection.sub_visible,
        }
    }
}
