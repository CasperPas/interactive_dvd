//! Pairs collected button sets with the subpicture unit a player would be
//! showing, and renders them.
//!
//! The walker reports subpicture units and button sets per cell in stream
//! order. For each (cell, stream) the most recent units are kept (a small,
//! fixed number, so memory stays constant). A set is drawn over the unit
//! active at its start: the last one with PTS at or before the start, or
//! failing that the first one that appears before the set ends.

use std::collections::{BTreeMap, VecDeque};

use dvd_parser::vob::{CellPresentation, CollectedButtonSet, SpuPacket};

use crate::decoded_spu::DecodedSpu;
use crate::error::SpuError;
use crate::palette::rgb_palette;
use crate::render_button_set::{RenderedButtonSet, render_button_set};

/// Units kept per (cell, stream).
const HISTORY: usize = 8;

/// A rendered set plus what it was drawn from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedOverlay {
    /// Physical subpicture stream used.
    pub stream: u8,
    /// PTS of the unit drawn, `None` when no unit was found.
    pub spu_pts: Option<u64>,
    pub images: RenderedButtonSet,
}

/// Recent subpicture units per cell, keyed by (VOB ID, Cell ID, stream).
#[derive(Debug, Clone, Default)]
pub struct ButtonSetOverlay {
    history: BTreeMap<(u16, u8, u8), VecDeque<SpuPacket>>,
}

impl ButtonSetOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a unit of cell (`vob_id`, `cell_id`).
    pub fn subpicture(&mut self, vob_id: u16, cell_id: u8, unit: SpuPacket) {
        let units = self
            .history
            .entry((vob_id, cell_id, unit.stream))
            .or_default();
        if units.len() == HISTORY {
            units.pop_front();
        }
        units.push_back(unit);
    }

    /// Forgets the units of a finished cell.
    pub fn end_cell(&mut self, vob_id: u16, cell_id: u8) {
        self.history
            .retain(|&(v, c, _), _| (v, c) != (vob_id, cell_id));
    }

    /// Renders `set` with the cell's presentation (palette, stream) on a
    /// `frame` = (width, height) frame. A unit that fails to decode is an
    /// error; the caller may render without it via [`Self::render_without_spu`].
    pub fn render(
        &self,
        set: &CollectedButtonSet,
        presentation: Option<&CellPresentation>,
        frame: (u32, u32),
    ) -> Result<RenderedOverlay, SpuError> {
        let stream = presentation.map_or(0, |p| p.subpicture_stream);
        let unit = self.unit_for(set, stream);
        let spu = unit
            .map(|u| DecodedSpu::decode(&u.data, frame.0, frame.1))
            .transpose()?;
        Ok(draw(
            set,
            presentation,
            frame,
            stream,
            spu.as_ref(),
            unit.map(|u| u.pts),
        ))
    }

    /// Renders `set` with no subpicture (transparent base, empty highlights).
    pub fn render_without_spu(
        set: &CollectedButtonSet,
        presentation: Option<&CellPresentation>,
        frame: (u32, u32),
    ) -> RenderedOverlay {
        let stream = presentation.map_or(0, |p| p.subpicture_stream);
        draw(set, presentation, frame, stream, None, None)
    }

    fn unit_for(&self, set: &CollectedButtonSet, stream: u8) -> Option<&SpuPacket> {
        let units = self.history.get(&(set.vob_id, set.cell_id, stream))?;
        let start = u64::from(set.start_ptm);
        units
            .iter()
            .rev()
            .find(|u| u.pts <= start)
            .or_else(|| units.iter().find(|u| u.pts < u64::from(set.end_ptm)))
    }
}

fn draw(
    set: &CollectedButtonSet,
    presentation: Option<&CellPresentation>,
    frame: (u32, u32),
    stream: u8,
    spu: Option<&DecodedSpu>,
    spu_pts: Option<u64>,
) -> RenderedOverlay {
    let palette = rgb_palette(presentation.map_or(&[][..], |p| &p.palette));
    let hl = &set.highlight;
    RenderedOverlay {
        stream,
        spu_pts,
        images: render_button_set(spu, &palette, hl.display_buttons(), &hl.color_table, frame),
    }
}
