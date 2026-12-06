//! Timeline of unique cells (timeline units).

use serde::{Deserialize, Serialize};

/// Unit of the numbers in [`TimelineRange`] and in button set ranges.
///
/// A navigation-only manifest built straight from the IFO tables uses
/// sectors (ranges inside the domain's VOB set); the packer replaces them
/// with measured seconds on the output timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineUnit {
    Sectors,
    Seconds,
}

/// Start (inclusive) and end (exclusive) of one timeline unit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimelineRange {
    pub start: f64,
    pub end: f64,
}

/// Key of a timeline unit: `<domain>/v<VOB ID>c<Cell ID>`.
pub fn timeline_key(domain: &str, vob_id: u16, cell_id: u8) -> String {
    format!("{domain}/v{vob_id}c{cell_id}")
}
