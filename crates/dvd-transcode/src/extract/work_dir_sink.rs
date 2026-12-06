//! Writes what the VOB walker routes into the work directory: one
//! `segments/<name>.vob` per segment, VobSub pairs for title subpicture
//! streams, rendered button-set images in the overlay store, and the
//! segment's JSON record. Files are written as `.part` and renamed when the
//! segment ends; the JSON goes last, so an interrupted run redoes the segment.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use dvd_core::manifest::timeline_key;
use dvd_parser::error::{ParseError, Result};
use dvd_parser::vob::{
    CollectedButtonSet, DomainPlan, ElementaryStream, ExtractSink, Progress, SegmentSummary,
    SpuPacket, pad_out_packet, parse_pci, pes_packets, split_nav_pack,
};
use dvd_spu::{ButtonSetOverlay, OverlayStore};

use super::segment_files::{OpenSegment, io_err, segment_record};
use super::segment_records::{ButtonSetRecord, SegmentRecord, button_set};
use super::segment_vobsub::open_vobsub;
use crate::job_events::{CancelToken, EventSender, PackEvent};

/// Sink that fills the work directory for one domain.
#[derive(Debug)]
pub struct WorkDirSink<'a> {
    segments_dir: PathBuf,
    plan: &'a DomainPlan,
    store: &'a OverlayStore,
    overlay: ButtonSetOverlay,
    open: BTreeMap<usize, OpenSegment>,
    events: &'a EventSender,
    cancel: &'a CancelToken,
    /// Last whole percentage reported for the domain.
    reported_percent: Option<u64>,
}

impl<'a> WorkDirSink<'a> {
    pub fn new(
        segments_dir: &Path,
        plan: &'a DomainPlan,
        store: &'a OverlayStore,
        events: &'a EventSender,
        cancel: &'a CancelToken,
    ) -> Self {
        Self {
            segments_dir: segments_dir.to_path_buf(),
            plan,
            store,
            overlay: ButtonSetOverlay::new(),
            open: BTreeMap::new(),
            events,
            cancel,
            reported_percent: None,
        }
    }

    fn frame(&self) -> (u32, u32) {
        let v = &self.plan.input.video;
        (u32::from(v.width), u32::from(v.height))
    }

    /// Renders `set`, stores its PNGs and returns the manifest record plus
    /// a warning when the subpicture could not be decoded.
    fn render(
        &self,
        segment: usize,
        cell: usize,
        set: &CollectedButtonSet,
    ) -> Result<(ButtonSetRecord, Option<String>)> {
        let planned = &self.plan.segments[segment].cells[cell];
        let presentation = planned.presentation.as_ref();
        let frame = self.frame();
        let mut warning = None;
        let rendered = match self.overlay.render(set, presentation, frame) {
            Ok(r) => r,
            Err(e) => {
                warning = Some(format!(
                    "v{}c{}: subpicture not decodable ({e}); button set rendered without it",
                    set.vob_id, set.cell_id
                ));
                ButtonSetOverlay::render_without_spu(set, presentation, frame)
            }
        };
        let names = super::overlay_images::store_images(self.store, &rendered.images)
            .map_err(io_err(&self.segments_dir))?;
        let key = timeline_key(&self.plan.input.domain, set.vob_id, set.cell_id);
        let record = ButtonSetRecord {
            set: button_set(key, set, names),
            stream: rendered.stream,
        };
        Ok((record, warning))
    }
}

impl ExtractSink for WorkDirSink<'_> {
    fn is_complete(&mut self, plan: &DomainPlan, segment: usize) -> bool {
        let name = &plan.segments[segment].name;
        let json = self.segments_dir.join(format!("{name}.json"));
        let Some(record) = std::fs::read(&json)
            .ok()
            .and_then(|b| serde_json::from_slice::<SegmentRecord>(&b).ok())
        else {
            return false;
        };
        let size_ok = std::fs::metadata(self.segments_dir.join(&record.file))
            .is_ok_and(|m| m.len() == record.sectors_written * 2048);
        size_ok
            && record.subpictures.iter().all(|s| {
                self.segments_dir.join(&s.idx).is_file() && self.segments_dir.join(&s.sub).is_file()
            })
    }

    fn begin_segment(&mut self, plan: &DomainPlan, segment: usize) -> Result<()> {
        let name = &plan.segments[segment].name;
        let open = OpenSegment::create(&self.segments_dir, name)?;
        self.open.insert(segment, open);
        Ok(())
    }

    fn pack(&mut self, segment: usize, _cell: usize, pack: &[u8]) -> Result<()> {
        if self.cancel.is_cancelled() {
            return Err(ParseError::invalid(&self.plan.input.domain, 0, "cancelled"));
        }
        let is_menu = self.plan.input.is_menu();
        let input = &self.plan.input;
        let planned = &self.plan.segments[segment];
        let segments_dir = &self.segments_dir;
        let Some(open) = self.open.get_mut(&segment) else {
            return Ok(());
        };
        if open.origin_ptm.is_none()
            && let Some(pci) = split_nav_pack(pack).and_then(|n| parse_pci(n.pci))
        {
            open.origin_ptm = Some(pci.vobu_start_ptm);
        }
        let mut copy: Option<Vec<u8>> = None;
        for pes in pes_packets(pack) {
            let ElementaryStream::Subpicture(stream) = pes.elementary_stream() else {
                continue;
            };
            if is_menu {
                // Menu subpictures become overlay images, not stream data.
                let c = copy.get_or_insert_with(|| pack.to_vec());
                pad_out_packet(c, pes.offset, pes.total_len);
            } else if !open.vobsubs.contains_key(&stream) {
                let origin = u64::from(open.origin_ptm.unwrap_or(0));
                let out = open_vobsub(segments_dir, input, planned, stream, origin)?;
                open.vobsubs.insert(stream, out);
            }
        }
        if !is_menu {
            for out in open.vobsubs.values_mut() {
                out.write_pack(pack)?;
            }
        }
        let data = copy.as_deref().unwrap_or(pack);
        open.vob.write_all(data).map_err(io_err(&open.vob_part))
    }

    fn subpicture(&mut self, segment: usize, cell: usize, unit: SpuPacket) -> Result<()> {
        let c = &self.plan.segments[segment].cells[cell];
        self.overlay.subpicture(c.vob_id, c.cell_id, unit);
        Ok(())
    }

    fn button_set(&mut self, segment: usize, cell: usize, set: CollectedButtonSet) -> Result<()> {
        let (record, warning) = self.render(segment, cell, &set)?;
        if let Some(open) = self.open.get_mut(&segment) {
            open.button_sets.push(record);
            open.warnings.extend(warning);
        }
        Ok(())
    }

    fn end_segment(&mut self, segment: usize, summary: SegmentSummary) -> Result<()> {
        let Some(open) = self.open.remove(&segment) else {
            return Ok(());
        };
        let planned = &self.plan.segments[segment];
        for c in &planned.cells {
            self.overlay.end_cell(c.vob_id, c.cell_id);
        }
        let finished = open.finish()?;
        let record = segment_record(&self.plan.input.domain, planned, summary, finished);
        let json = self.segments_dir.join(format!("{}.json", planned.name));
        let part = json.with_extension("json.part");
        let bytes = serde_json::to_vec_pretty(&record)
            .map_err(|e| ParseError::invalid(&planned.name, 0, e.to_string()))?;
        let mut file = BufWriter::new(File::create(&part).map_err(io_err(&part))?);
        file.write_all(&bytes)
            .and_then(|_| file.flush())
            .map_err(io_err(&part))?;
        drop(file);
        std::fs::rename(&part, &json).map_err(io_err(&json))
    }

    fn progress(&mut self, p: &Progress<'_>) {
        let percent = (p.sectors_done * 100)
            .checked_div(p.sectors_total)
            .unwrap_or(100);
        if self.reported_percent != Some(percent) {
            self.reported_percent = Some(percent);
            self.events.send(PackEvent::Extract {
                domain: p.domain.to_owned(),
                sectors_done: p.sectors_done,
                sectors_total: p.sectors_total,
                resumed: p.skipped,
            });
        }
    }
}
