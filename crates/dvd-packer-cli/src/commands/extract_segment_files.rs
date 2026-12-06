//! Files of one segment while it is being written, and its JSON record.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use dvd_core::manifest::timeline_key;
use dvd_parser::error::{ParseError, Result};
use dvd_parser::vob::{Segment, SegmentSummary};

use super::extract_records::{
    ButtonSetRecord, CellRecord, SegmentRecord, VobSubRecord, range_pairs,
};
use super::extract_vobsub::VobSubOut;

/// Maps an I/O error to a [`ParseError`] naming `path`.
pub fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> ParseError + '_ {
    move |e| ParseError::io(&path.display().to_string(), e)
}

/// A segment whose `.vob.part` is open.
#[derive(Debug)]
pub struct OpenSegment {
    pub vob: BufWriter<File>,
    pub vob_part: PathBuf,
    vob_final: PathBuf,
    pub origin_ptm: Option<u32>,
    pub vobsubs: BTreeMap<u8, VobSubOut>,
    pub button_sets: Vec<ButtonSetRecord>,
    pub warnings: Vec<String>,
}

/// What a finished segment produced besides its summary.
#[derive(Debug)]
pub struct FinishedSegment {
    pub file: String,
    pub origin_ptm: Option<u32>,
    pub subpictures: Vec<VobSubRecord>,
    pub button_sets: Vec<ButtonSetRecord>,
    pub warnings: Vec<String>,
}

impl OpenSegment {
    /// Creates `<dir>/<name>.vob.part`.
    pub fn create(dir: &Path, name: &str) -> Result<Self> {
        let vob_final = dir.join(format!("{name}.vob"));
        let vob_part = dir.join(format!("{name}.vob.part"));
        let file = File::create(&vob_part)
            .map_err(|e| ParseError::io(&vob_part.display().to_string(), e))?;
        Ok(Self {
            vob: BufWriter::with_capacity(1 << 20, file),
            vob_part,
            vob_final,
            origin_ptm: None,
            vobsubs: BTreeMap::new(),
            button_sets: Vec::new(),
            warnings: Vec::new(),
        })
    }

    /// Flushes and renames every file of the segment into place.
    pub fn finish(mut self) -> Result<FinishedSegment> {
        let label = self.vob_part.display().to_string();
        self.vob.flush().map_err(|e| ParseError::io(&label, e))?;
        drop(self.vob);
        std::fs::rename(&self.vob_part, &self.vob_final).map_err(|e| ParseError::io(&label, e))?;
        let subpictures = self
            .vobsubs
            .into_values()
            .map(VobSubOut::finish)
            .collect::<Result<Vec<_>>>()?;
        let file = self
            .vob_final
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(FinishedSegment {
            file,
            origin_ptm: self.origin_ptm,
            subpictures,
            button_sets: self.button_sets,
            warnings: self.warnings,
        })
    }
}

/// Builds the JSON record of a finished segment.
pub fn segment_record(
    domain: &str,
    planned: &Segment,
    summary: SegmentSummary,
    finished: FinishedSegment,
) -> SegmentRecord {
    let cells = planned
        .cells
        .iter()
        .zip(&summary.cells)
        .map(|(p, s)| CellRecord {
            cell_ref: timeline_key(domain, p.vob_id, p.cell_id),
            vob: p.vob_id,
            cell: p.cell_id,
            first_pts: s.first_ptm,
            last_pts: s.last_ptm,
            sectors: s.sectors,
            ranges: range_pairs(&p.ranges),
            nav_packs: s.nav_packs,
            nav_id_mismatches: s.nav_id_mismatches,
            referenced: p.referenced,
            angle: p.angle,
            ifo_duration: p.ifo_duration_ms.map(|ms| ms as f64 / 1000.0),
        })
        .collect();
    let mut warnings = summary.warnings;
    warnings.extend(finished.warnings);
    for c in &summary.cells {
        if c.nav_id_mismatches > 0 {
            warnings.push(format!(
                "v{}c{}: {} NAV packs name another VOB/Cell ID than the C_ADT",
                c.vob_id, c.cell_id, c.nav_id_mismatches
            ));
        }
        if c.spu_units_dropped > 0 {
            warnings.push(format!(
                "v{}c{}: {} incomplete subpicture units dropped",
                c.vob_id, c.cell_id, c.spu_units_dropped
            ));
        }
    }
    SegmentRecord {
        name: planned.name.clone(),
        domain: domain.to_owned(),
        file: finished.file,
        routed: planned.routed,
        cells,
        streams: summary.streams.into_iter().collect(),
        sectors_written: summary.sectors_written,
        sectors_skipped: summary.sectors_skipped,
        origin_ptm: finished.origin_ptm,
        subpictures: finished.subpictures,
        button_sets: finished.button_sets,
        warnings,
    }
}
