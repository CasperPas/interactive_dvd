//! mpv's `track-list` and `chapter-list` properties as plain data, for the
//! track menus and the chapter marks of the seek bar.

use serde::Deserialize;

use crate::dvd::track_selector::TrackKind;

/// One audio or subtitle track as mpv lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTrack {
    pub id: i64,
    pub kind: TrackKind,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<u32>,
    pub selected: bool,
    /// Loaded from a separate file (for example a dropped subtitle).
    pub external: bool,
    /// Matroska TrackNumber (`src-id`; 0 under the libavformat demuxer).
    pub src_id: Option<u32>,
    /// TrackEntry position under the libavformat demuxer.
    pub ff_index: Option<usize>,
}

impl MediaTrack {
    /// Menu label: the track's title when it has one (packed DVD tracks
    /// carry language and format in it), else language, codec and channels.
    pub fn label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(t) = self.title.as_deref().filter(|t| !t.is_empty()) {
            parts.push(t.to_owned());
        } else {
            if let Some(l) = self
                .lang
                .as_deref()
                .filter(|l| !l.is_empty() && *l != "und")
            {
                parts.push(l.to_owned());
            }
            let mut detail = self.codec.clone().unwrap_or_default();
            if let Some(ch) = self.channels {
                detail = format!("{detail} {ch} ch").trim().to_owned();
            }
            if !detail.is_empty() {
                parts.push(format!("({detail})"));
            }
        }
        if self.external {
            parts.push("[file]".to_owned());
        }
        if parts.is_empty() {
            format!("Track {}", self.id)
        } else {
            parts.join(" ")
        }
    }
}

#[derive(Deserialize)]
struct RawTrack {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    lang: Option<String>,
    title: Option<String>,
    codec: Option<String>,
    #[serde(rename = "demux-channel-count")]
    channels: Option<u32>,
    #[serde(default)]
    selected: bool,
    #[serde(default)]
    external: bool,
    #[serde(rename = "src-id")]
    src_id: Option<u32>,
    #[serde(rename = "ff-index")]
    ff_index: Option<usize>,
}

/// Audio and subtitle tracks of a `track-list` JSON value (video tracks
/// and unknown kinds are skipped).
pub fn parse_track_list(json: &str) -> Result<Vec<MediaTrack>, serde_json::Error> {
    let raw: Vec<RawTrack> = serde_json::from_str(json)?;
    Ok(raw
        .into_iter()
        .filter_map(|t| {
            let kind = match t.kind.as_str() {
                "audio" => TrackKind::Audio,
                "sub" => TrackKind::Sub,
                _ => return None,
            };
            Some(MediaTrack {
                id: t.id,
                kind,
                lang: t.lang,
                title: t.title,
                codec: t.codec,
                channels: t.channels,
                selected: t.selected,
                external: t.external,
                src_id: t.src_id,
                ff_index: t.ff_index,
            })
        })
        .collect())
}

#[derive(Deserialize)]
struct RawChapter {
    time: f64,
}

/// Chapter start times (seconds) of a `chapter-list` JSON value, sorted.
pub fn parse_chapter_list(json: &str) -> Result<Vec<f64>, serde_json::Error> {
    let raw: Vec<RawChapter> = serde_json::from_str(json)?;
    let mut times: Vec<f64> = raw.into_iter().map(|c| c.time).collect();
    times.sort_by(f64::total_cmp);
    Ok(times)
}
