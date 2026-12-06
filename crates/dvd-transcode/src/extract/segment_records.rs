//! JSON records of the extraction work directory.
//!
//! - `segments/<name>.json`: [`SegmentRecord`], written last for a segment,
//!   so its presence (with a matching `.vob` size) marks the segment done.
//! - `button-sets.json`: all [`ButtonSetRecord`]s in disc order.
//! - `sector-map.json`: [`SectorMapEntry`] per timeline unit key.

use std::collections::BTreeMap;

use dvd_core::manifest::{Button, ButtonNav, ButtonSet};
use dvd_core::vm::VmCommand;
use dvd_parser::vob::{CollectedButtonSet, ElementaryStream, SectorRange};
use serde::{Deserialize, Serialize};

/// One segment: a program stream of contiguous cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SegmentRecord {
    pub name: String,
    pub domain: String,
    /// Program stream file in `segments/`.
    pub file: String,
    /// Filled by NAV-pack routing out of an interleaved span.
    pub routed: bool,
    pub cells: Vec<CellRecord>,
    /// Elementary streams present (menu subpictures are padded out of the
    /// file but still listed).
    pub streams: Vec<ElementaryStream>,
    pub sectors_written: u64,
    pub sectors_skipped: u64,
    /// PTM (90 kHz) of the first VOBU: time 0 of the VobSub timestamps.
    pub origin_ptm: Option<u32>,
    pub subpictures: Vec<VobSubRecord>,
    pub button_sets: Vec<ButtonSetRecord>,
    pub warnings: Vec<String>,
}

/// One cell of a segment, in file order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellRecord {
    /// Timeline unit key `<domain>/v<VOB ID>c<Cell ID>`.
    #[serde(rename = "ref")]
    pub cell_ref: String,
    pub vob: u16,
    pub cell: u8,
    /// Start PTM of the first VOBU and end PTM of the last (90 kHz).
    pub first_pts: Option<u32>,
    pub last_pts: Option<u32>,
    pub sectors: u64,
    /// C_ADT sector ranges `[first, last]`, inclusive, set-relative.
    pub ranges: Vec<[u32; 2]>,
    pub nav_packs: u32,
    pub nav_id_mismatches: u32,
    pub referenced: bool,
    pub angle: bool,
    /// Cell playback time from the IFO, seconds.
    pub ifo_duration: Option<f64>,
}

/// One `.idx`/`.sub` pair of a title subpicture stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VobSubRecord {
    /// Physical subpicture stream (0..=31).
    pub stream: u8,
    pub idx: String,
    pub sub: String,
    pub entries: u32,
    pub language: Option<String>,
}

/// A manifest button set plus the subpicture stream it was drawn from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ButtonSetRecord {
    #[serde(flatten)]
    pub set: ButtonSet,
    pub stream: u8,
}

/// Where a timeline unit's sectors are and which segment holds them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectorMapEntry {
    pub domain: String,
    pub vob: u16,
    pub cell: u8,
    pub segment: String,
    pub ranges: Vec<[u32; 2]>,
    pub referenced: bool,
    pub angle: bool,
}

/// `[first, last]` pairs of sector ranges.
pub fn range_pairs(ranges: &[SectorRange]) -> Vec<[u32; 2]> {
    ranges.iter().map(|r| [r.first, r.last]).collect()
}

/// Image names of one rendered set: base, then (select, action) per button.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageNames {
    pub base: Option<String>,
    pub buttons: Vec<(Option<String>, Option<String>)>,
}

/// Builds the manifest button set of `set` (display group buttons only).
pub fn button_set(cell_ref: String, set: &CollectedButtonSet, images: ImageNames) -> ButtonSet {
    let hl = &set.highlight;
    let mut names = images.buttons.into_iter();
    ButtonSet {
        cell_ref,
        from: set.from,
        to: set.to,
        base: images.base,
        forced_select: hl.forced_select,
        forced_action: hl.forced_action,
        buttons: (1u8..)
            .zip(hl.display_buttons())
            .map(|(id, b)| {
                let (select, action) = names.next().unwrap_or_default();
                Button {
                    id,
                    rect: [b.x_start, b.y_start, b.x_end, b.y_end],
                    auto_action: b.auto_action,
                    nav: ButtonNav {
                        up: b.up,
                        down: b.down,
                        left: b.left,
                        right: b.right,
                    },
                    select,
                    action,
                    cmd: VmCommand::new(b.command.0),
                }
            })
            .collect(),
    }
}

/// Map from timeline key to entry, sorted by key.
pub type SectorMap = BTreeMap<String, SectorMapEntry>;
