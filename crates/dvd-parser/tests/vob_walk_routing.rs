//! Walking a synthetic title VOB: C_ADT routing with a NAV cross-check,
//! interleaved angle units routed by the VOB/Cell ID in each NAV pack,
//! sectors before the first NAV pack skipped, resume, button sets and
//! subpicture units reported per cell.

mod common;

use std::collections::BTreeMap;

use common::MemorySource;
use common::domain_input_builder::title_domain;
use common::vob_pack_builder::{HliSpec, NavSpec, nav_pack, spu_pack, video_pack};
use dvd_parser::error::Result;
use dvd_parser::vob::{
    CollectedButtonSet, DomainPlan, ExtractSink, Progress, SegmentSummary, SpuPacket, plan_domain,
    walk_domain,
};

#[derive(Default)]
struct Collect {
    complete: Vec<usize>,
    packs: BTreeMap<usize, Vec<Vec<u8>>>,
    spus: Vec<(usize, usize, SpuPacket)>,
    sets: Vec<(usize, usize, CollectedButtonSet)>,
    summaries: BTreeMap<usize, SegmentSummary>,
    last_progress: (u64, u64),
}

impl ExtractSink for Collect {
    fn is_complete(&mut self, _: &DomainPlan, segment: usize) -> bool {
        self.complete.contains(&segment)
    }
    fn begin_segment(&mut self, _: &DomainPlan, segment: usize) -> Result<()> {
        self.packs.insert(segment, Vec::new());
        Ok(())
    }
    fn pack(&mut self, segment: usize, _: usize, pack: &[u8]) -> Result<()> {
        self.packs.entry(segment).or_default().push(pack.to_vec());
        Ok(())
    }
    fn subpicture(&mut self, segment: usize, cell: usize, unit: SpuPacket) -> Result<()> {
        self.spus.push((segment, cell, unit));
        Ok(())
    }
    fn button_set(&mut self, segment: usize, cell: usize, set: CollectedButtonSet) -> Result<()> {
        self.sets.push((segment, cell, set));
        Ok(())
    }
    fn end_segment(&mut self, segment: usize, summary: SegmentSummary) -> Result<()> {
        self.summaries.insert(segment, summary);
        Ok(())
    }
    fn progress(&mut self, p: &Progress<'_>) {
        self.last_progress = (p.sectors_done, p.sectors_total);
    }
}

fn nav(vob_id: u16, cell_id: u8, start: u32, end: u32, hli: Option<HliSpec>) -> Vec<u8> {
    nav_pack(&NavSpec {
        sector: 0,
        vobu_start_ptm: start,
        vobu_end_ptm: end,
        vob_id,
        cell_id,
        hli,
    })
}

/// Sectors 0..=3: cell v1c1 (a stray video pack, then one VOBU with
/// buttons and a subpicture unit). Sectors 4..=13: angle cells v2c1 and
/// v2c2 interleaved, plus a VOBU naming an unknown cell.
fn disc() -> (MemorySource, DomainPlan) {
    let spu_unit = [0x00, 0x06, 0x00, 0x04, 0xAB, 0xCD];
    let packs = [
        video_pack(0xEE),
        nav(1, 1, 1000, 4000, Some(HliSpec::new(1, 1000, u32::MAX))),
        video_pack(1),
        spu_pack(0, Some(1000), &spu_unit),
        nav(2, 1, 5000, 6000, None),
        video_pack(21),
        nav(2, 2, 5000, 6000, None),
        video_pack(22),
        nav(2, 1, 6000, 7000, None),
        video_pack(21),
        nav(2, 2, 6000, 7000, None),
        video_pack(22),
        nav(7, 7, 0, 0, None),
        video_pack(99),
    ];
    let vob: Vec<u8> = packs.concat();
    let source = MemorySource(BTreeMap::from([("VTS_01_1.VOB".to_owned(), vob)]));
    let addresses = [
        (1, 1, 0, 3),
        (2, 1, 4, 5),
        (2, 2, 6, 7),
        (2, 1, 8, 9),
        (2, 2, 10, 13),
    ];
    let input = title_domain(&addresses, &[(1, 1, false), (2, 1, true), (2, 2, true)]);
    let mut always = |_: &_, _: &_| true;
    (source, plan_domain(input, &mut always))
}

#[test]
fn interleaved_units_go_to_their_angle_cell() {
    let (source, plan) = disc();
    assert_eq!(plan.segments.len(), 3);
    let mut sink = Collect::default();
    walk_domain(&source, &plan, &mut sink).unwrap();

    let tags = |seg: usize| -> Vec<u8> {
        sink.packs[&seg]
            .iter()
            .filter(|p| p[0x11] == 0xE0)
            .map(|p| p[0x17])
            .collect()
    };
    assert_eq!(tags(1), [21, 21], "angle 1 gets only its own units");
    assert_eq!(tags(2), [22, 22], "angle 2 gets only its own units");
    assert_eq!(sink.packs[&1].len(), 4);
    let a2 = &sink.summaries[&2];
    assert_eq!((a2.sectors_written, a2.cells[0].nav_packs), (4, 2));
    assert_eq!(
        (a2.cells[0].first_ptm, a2.cells[0].last_ptm),
        (Some(5000), Some(7000))
    );
    // The unknown VOBU (2 sectors) is counted on the span's first segment.
    assert_eq!(sink.summaries[&1].sectors_skipped, 2);
    assert_eq!(sink.last_progress, (14, 14));

    // Direct cell: the stray pack before the NAV pack is skipped.
    let v1 = &sink.summaries[&0];
    assert_eq!((v1.sectors_written, v1.sectors_skipped), (3, 1));
    assert_eq!(v1.warnings.len(), 1);
    assert_eq!(v1.cells[0].nav_id_mismatches, 0);
    let written: u64 = sink
        .summaries
        .values()
        .map(|s| s.sectors_written + s.sectors_skipped)
        .sum();
    assert_eq!(written, 14, "written + skipped equals the C_ADT total");
}

#[test]
fn button_sets_and_subpictures_are_reported_per_cell() {
    let (source, plan) = disc();
    let mut sink = Collect::default();
    walk_domain(&source, &plan, &mut sink).unwrap();
    assert_eq!(sink.spus.len(), 1);
    let (seg, cell, unit) = &sink.spus[0];
    assert_eq!((*seg, *cell, unit.stream, unit.pts), (0, 0, 0, 1000));
    assert_eq!(unit.data, [0x00, 0x06, 0x00, 0x04, 0xAB, 0xCD]);

    assert_eq!(sink.sets.len(), 1);
    let (_, _, set) = &sink.sets[0];
    assert_eq!((set.vob_id, set.cell_id), (1, 1));
    assert_eq!(set.from, 0.0);
    assert!(
        (set.to - 3000.0 / 90_000.0).abs() < 1e-9,
        "open set ends at the cell end"
    );
    assert_eq!(set.highlight.buttons.len(), 2);
}

#[test]
fn complete_spans_are_skipped_on_resume() {
    let (source, plan) = disc();
    let mut sink = Collect {
        complete: vec![1, 2],
        ..Collect::default()
    };
    walk_domain(&source, &plan, &mut sink).unwrap();
    assert_eq!(sink.summaries.keys().copied().collect::<Vec<_>>(), [0]);
    assert_eq!(sink.last_progress, (14, 14));
}

#[test]
fn nav_id_mismatch_is_counted_but_c_adt_wins() {
    let packs = [nav(1, 9, 0, 3003, None), video_pack(1)];
    let source = MemorySource(BTreeMap::from([(
        "VTS_01_1.VOB".to_owned(),
        packs.concat(),
    )]));
    let input = title_domain(&[(1, 1, 0, 1)], &[(1, 1, false)]);
    let mut always = |_: &_, _: &_| true;
    let plan = plan_domain(input, &mut always);
    let mut sink = Collect::default();
    walk_domain(&source, &plan, &mut sink).unwrap();
    let s = &sink.summaries[&0];
    assert_eq!((s.sectors_written, s.cells[0].nav_id_mismatches), (2, 1));
}
