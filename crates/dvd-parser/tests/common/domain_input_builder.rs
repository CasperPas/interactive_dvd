//! Builds a [`DomainInput`] for planning and walking tests from the fixture
//! disc's title set, with chosen C_ADT entries and PGC cells.

use dvd_parser::model::{BlockMode, BlockType, CellAddress, CellPosition, Pgc};
use dvd_parser::parse_disc;
use dvd_parser::source::VobSetKind;
use dvd_parser::vob::DomainInput;

use super::MemorySource;
use super::fixture_disc::fixture_files;

/// One PGC cell: (VOB ID, Cell ID, part of an angle block).
pub type PgcCell = (u16, u8, bool);

/// A title domain of VTS 1 with `addresses` and one PGC playing `cells`.
pub fn title_domain(addresses: &[(u16, u8, u32, u32)], cells: &[PgcCell]) -> DomainInput {
    let disc = parse_disc(&MemorySource(fixture_files())).expect("fixture parses");
    let vts = &disc.title_sets[0];
    let template: Pgc = vts.title_pgcs[0].pgc.clone();
    let model_cell = template.cells[0].clone();
    let mut pgc = template;
    pgc.cells = cells
        .iter()
        .enumerate()
        .map(|(i, &(_, _, angle))| {
            let mut c = model_cell.clone();
            c.block_type = if angle {
                BlockType::Angle
            } else {
                BlockType::None
            };
            c.block_mode = match (angle, i) {
                (false, _) => BlockMode::NotInBlock,
                (true, _) if i + 1 == cells.len() || !cells[i + 1].2 => BlockMode::Last,
                (true, 0) => BlockMode::First,
                (true, _) if !cells[i - 1].2 => BlockMode::First,
                _ => BlockMode::InBlock,
            };
            c
        })
        .collect();
    pgc.cell_positions = cells
        .iter()
        .map(|&(vob_id, cell_id, _)| CellPosition { vob_id, cell_id })
        .collect();
    DomainInput {
        domain: "vts1t".to_owned(),
        kind: VobSetKind::VtsTitle(1),
        video: vts.title_streams.video.clone(),
        addresses: addresses
            .iter()
            .map(
                |&(vob_id, cell_id, first_sector, last_sector)| CellAddress {
                    vob_id,
                    cell_id,
                    first_sector,
                    last_sector,
                },
            )
            .collect(),
        vobu_starts: Vec::new(),
        pgcs: vec![pgc],
        subpicture_languages: Default::default(),
    }
}
