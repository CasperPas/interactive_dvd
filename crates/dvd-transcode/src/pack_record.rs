//! `sector-map.json` as attached to a pack: for every timeline unit its
//! sectors, segment, measured timeline range and button sets, plus the
//! pack-wide facts the manifest needs beyond the IFO files (structure
//! options, video track, track numbers, frame placement).
//!
//! Together with `ifo.zip` it is enough to rebuild `manifest.json`
//! ([`manifest_from_record`]); the packer itself builds the manifest that
//! way, so the attached manifest is a derived view by construction.

use std::collections::BTreeMap;

use dvd_core::manifest::{
    ButtonSet, DomainTracks, FinalizeInputs, Manifest, OverlayPlacement, StructureOptions,
    TimelineRange, VideoInfo, apply_structure, build_navigation, finalize,
};
use dvd_parser::Disc;
use serde::{Deserialize, Serialize};

use crate::error::{Result, TranscodeError};
use crate::extract::SectorMapEntry;
use crate::ifo_archive::{MemoryIfoSource, read_stored_zip};

/// The attached sector map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackRecord {
    pub format_version: String,
    pub structure: StructureOptions,
    pub video: VideoInfo,
    /// Matroska track numbers per domain, read back from the file.
    pub tracks: BTreeMap<String, DomainTracks>,
    /// Placement of each domain's source frame in the output frame.
    pub overlays: BTreeMap<String, OverlayPlacement>,
    /// Every extracted timeline unit, by key.
    pub cells: BTreeMap<String, PackedCell>,
}

/// One timeline unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackedCell {
    #[serde(flatten)]
    pub sectors: SectorMapEntry,
    /// Measured range on the output timeline; `None` when the unit was not
    /// encoded (its PGCs were skipped).
    pub timeline: Option<TimelineRange>,
    /// Button sets of the unit as extracted (cell-relative seconds, source
    /// pixels), in disc order.
    pub button_sets: Vec<ButtonSet>,
}

/// The final manifest of a pack, from the parsed IFOs and the record.
pub fn manifest_from_record(disc: &Disc, record: &PackRecord) -> Result<Manifest> {
    let mut nav = build_navigation(disc);
    apply_structure(&mut nav, &record.structure)?;
    let inputs = FinalizeInputs {
        timeline: record
            .cells
            .iter()
            .filter_map(|(k, c)| c.timeline.map(|t| (k.clone(), t)))
            .collect(),
        tracks: record.tracks.clone(),
        button_sets: record
            .cells
            .values()
            .flat_map(|c| c.button_sets.iter().cloned())
            .collect(),
        video: record.video.clone(),
        overlays: record.overlays.clone(),
    };
    Ok(finalize(nav, inputs))
}

/// Rebuilds `manifest.json` from the bytes of the `ifo.zip` and
/// `sector-map.json` attachments.
pub fn rebuild_manifest(ifo_zip: &[u8], sector_map_json: &[u8]) -> Result<Manifest> {
    let files = read_stored_zip(ifo_zip).ok_or_else(|| TranscodeError::Probe {
        file: "ifo.zip".into(),
        message: "not a stored zip archive".into(),
    })?;
    let disc = dvd_parser::parse_disc(&MemoryIfoSource::new(files))?;
    let record: PackRecord =
        serde_json::from_slice(sector_map_json).map_err(|source| TranscodeError::Json {
            path: "sector-map.json".into(),
            source,
        })?;
    manifest_from_record(&disc, &record)
}

/// `manifest.json` bytes as written into a pack (pretty JSON).
pub fn manifest_json(m: &Manifest) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(m).map_err(|source| TranscodeError::Json {
        path: "manifest.json".into(),
        source,
    })
}
