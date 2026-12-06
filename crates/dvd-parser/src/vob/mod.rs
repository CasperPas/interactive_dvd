//! VOB contents and extraction.
//!
//! - Pack level: [`pes_packets`] (PES packets of a pack), [`split_nav_pack`],
//!   [`parse_pci`] (buttons, highlight) and [`parse_dsi`] (VOB/Cell IDs, ILVU).
//! - Planning: [`disc_domains`] lists the domains, [`plan_domain`] (or
//!   [`plan_domain_with_probe`]) cuts their cells into segments.
//! - Walking: [`walk_domain`] routes every pack to its segment and reports
//!   packs, subpicture units ([`SpuAssembler`]) and button sets
//!   ([`ButtonSetCollector`]) to an [`ExtractSink`].
//!
//! Parsers return `None` for data that does not have the expected shape;
//! nothing panics on bad input.

mod button_set_collector;
mod cell_extractor;
mod disc_domains;
mod dsi;
mod extract_events;
mod nav_pack;
mod pack_reader;
mod pci;
mod planned_cell;
mod segment_continuity;
mod segment_plan;
mod span_walk;
mod subpicture_demux;

pub use button_set_collector::{ButtonSetCollector, CollectedButtonSet};
pub use cell_extractor::walk_domain;
pub use disc_domains::{DomainInput, disc_domains};
pub use dsi::{Dsi, Interleaving, parse_dsi};
pub use extract_events::{CellSummary, ExtractSink, Progress, SegmentSummary};
pub use nav_pack::{NavPack, split_nav_pack};
pub use pack_reader::{
    ElementaryStream, PACK_SIZE, PADDING_STREAM, PRIVATE_STREAM_1, PRIVATE_STREAM_2, PesPacket,
    PesPackets, is_mpeg2_pack, pad_out_packet, pes_packets,
};
pub use pci::{Highlight, Pci, PciButton, parse_pci};
pub use planned_cell::{CellPresentation, PlannedCell, SectorRange};
pub use segment_continuity::{plan_domain_with_probe, pts_continuous};
pub use segment_plan::{DomainPlan, ReadSpan, Segment, plan_domain};
pub use subpicture_demux::{SpuAssembler, SpuPacket};
