//! What the window shows about an opened disc: the summary badge and the
//! title durations, read from the parsed IFO files.

use std::collections::BTreeSet;
use std::path::Path;

use dvd_parser::Disc;
use dvd_parser::model::{AspectRatio, TitleInfo, TvStandard};

/// The disc summary badge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscBadge {
    /// Provider id, else the folder or image name.
    pub name: String,
    pub titles: usize,
    /// Menu PGCs of the VMG and every title set.
    pub menus: usize,
    /// Playback time of the title domains' cells, each (VOB, cell) unit
    /// counted once however many PGCs play it.
    pub runtime_ms: u64,
    pub standard: &'static str,
    pub resolution: String,
    pub frame_rate: &'static str,
    pub aspect: &'static str,
}

impl DiscBadge {
    pub fn from_disc(disc: &Disc, source: &Path) -> Self {
        let menus = std::iter::once(disc.vmg.menus.as_ref())
            .chain(disc.title_sets.iter().map(|v| v.menus.as_ref()))
            .flatten()
            .flat_map(|t| &t.language_units)
            .map(|u| u.pgcs.len())
            .sum();
        let runtime_ms = disc
            .title_sets
            .iter()
            .map(|v| {
                let mut seen = BTreeSet::new();
                v.title_pgcs
                    .iter()
                    .flat_map(|e| e.pgc.cells.iter().zip(&e.pgc.cell_positions))
                    .filter(|(_, pos)| seen.insert((pos.vob_id, pos.cell_id)))
                    .map(|(cell, _)| cell.playback_time.as_millis())
                    .sum::<u64>()
            })
            .sum();
        // The title set of the longest title describes the main video.
        let main = (0..disc.vmg.titles.len())
            .max_by_key(|&i| title_millis(disc, i))
            .and_then(|i| {
                disc.title_sets
                    .get(usize::from(disc.vmg.titles[i].title_set).wrapping_sub(1))
            })
            .or(disc.title_sets.first());
        let video = main.map(|v| &v.title_streams.video);
        let (standard, frame_rate) = match video.map(|v| v.standard) {
            Some(TvStandard::Pal) => ("PAL", "25 fps"),
            Some(TvStandard::Ntsc) => ("NTSC", "29.97 fps"),
            _ => ("unknown standard", "unknown frame rate"),
        };
        Self {
            name: dvd_transcode::track_labels::source_title(disc, source),
            titles: disc.vmg.titles.len(),
            menus,
            runtime_ms,
            standard,
            resolution: video
                .map_or_else(|| "?".to_owned(), |v| format!("{}x{}", v.width, v.height)),
            frame_rate,
            aspect: match video.map(|v| v.aspect_ratio) {
                Some(AspectRatio::SixteenByNine) => "16:9",
                Some(AspectRatio::FourByThree) => "4:3",
                _ => "?",
            },
        }
    }

    /// One-line form: `16 titles · 9 menus · 1:58:02 · PAL 720x576 25 fps 16:9`.
    pub fn line(&self) -> String {
        format!(
            "{} titles · {} menus · {} · {} {} {} {}",
            self.titles,
            self.menus,
            format_millis(self.runtime_ms),
            self.standard,
            self.resolution,
            self.frame_rate,
            self.aspect
        )
    }
}

/// Playback time of disc title `index` (0-based): its distinct PGCs summed.
pub fn title_millis(disc: &Disc, index: usize) -> u64 {
    let Some(t) = disc.vmg.titles.get(index) else {
        return 0;
    };
    let Some(vts) = title_set_of(disc, t) else {
        return 0;
    };
    let pgcs: BTreeSet<u16> = vts
        .parts_of_title
        .get(usize::from(t.vts_title_number).wrapping_sub(1))
        .map(|p| p.iter().map(|c| c.pgc_number).collect())
        .unwrap_or_default();
    pgcs.iter()
        .filter_map(|n| vts.title_pgcs.get(usize::from(*n).wrapping_sub(1)))
        .map(|e| e.pgc.playback_time.as_millis())
        .sum()
}

fn title_set_of<'a>(disc: &'a Disc, t: &TitleInfo) -> Option<&'a dvd_parser::model::TitleSet> {
    disc.title_sets
        .get(usize::from(t.title_set).wrapping_sub(1))
}

/// `1:58:02` (hours, minutes, seconds).
pub fn format_millis(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
