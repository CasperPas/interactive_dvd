//! Navigation manifest + measured output facts -> final manifest.
//!
//! The navigation part (PGCs, titles, commands) comes from the IFO tables;
//! everything time- or track-related is replaced by what the packer
//! measured on the encoded and muxed output.

use std::collections::BTreeMap;

use super::Manifest;
use super::button_set::ButtonSet;
use super::output_video::{OverlayPlacement, VideoInfo};
use super::timeline::{TimelineRange, TimelineUnit};
use super::tracks::DomainTracks;

/// What the packer measured and decided for the output file.
#[derive(Debug, Clone, PartialEq)]
pub struct FinalizeInputs {
    /// Measured range of every encoded timeline unit, in seconds on the
    /// output timeline.
    pub timeline: BTreeMap<String, TimelineRange>,
    /// Matroska track numbers per domain, read back from the file.
    pub tracks: BTreeMap<String, DomainTracks>,
    /// Button sets as extracted: times relative to the cell start in
    /// seconds, rectangles in source pixels.
    pub button_sets: Vec<ButtonSet>,
    pub video: VideoInfo,
    /// Placement of each domain's source frame in the output frame.
    pub overlays: BTreeMap<String, OverlayPlacement>,
}

/// Builds the final manifest from the navigation manifest `nav` (with
/// structure options already applied) and the measured `inputs`.
///
/// Button sets of cells that were not encoded are dropped, the others are
/// clipped to their cell's measured length and their rectangles mapped into
/// output pixels through the domain's placement.
pub fn finalize(nav: Manifest, inputs: FinalizeInputs) -> Manifest {
    let mut m = nav;
    m.timeline_unit = TimelineUnit::Seconds;
    m.timeline = inputs.timeline;
    m.tracks = inputs.tracks;
    m.video = Some(inputs.video);
    for (domain, info) in &mut m.domains {
        info.overlay = inputs.overlays.get(domain).copied();
    }
    m.button_sets = inputs
        .button_sets
        .into_iter()
        .filter_map(|set| place_button_set(set, &m.timeline, &inputs.overlays))
        .collect();
    m
}

fn place_button_set(
    mut set: ButtonSet,
    timeline: &BTreeMap<String, TimelineRange>,
    overlays: &BTreeMap<String, OverlayPlacement>,
) -> Option<ButtonSet> {
    let range = timeline.get(&set.cell_ref)?;
    // Whole milliseconds, like the timeline, so the numbers read cleanly
    // and survive a JSON round trip.
    let ms = |t: f64| (t * 1000.0).round() / 1000.0;
    set.from = ms(set.from);
    set.to = ms(set.to.min(range.end - range.start));
    if set.from >= set.to {
        return None;
    }
    let domain = set.cell_ref.split('/').next().unwrap_or_default();
    if let Some(placement) = overlays.get(domain) {
        for b in &mut set.buttons {
            b.rect = placement.map_rect(b.rect);
        }
    }
    Some(set)
}
