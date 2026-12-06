//! Segment planning: merging contiguous cells, breaks at VOB ID changes,
//! sector gaps and timestamp discontinuities, angle cells standing alone and
//! interleaved cells routed out of one span.

mod common;

use common::MemorySource;
use common::domain_input_builder::title_domain;
use common::fixture_disc::fixture_files;
use dvd_parser::parse_disc;
use dvd_parser::source::VobSetKind;
use dvd_parser::vob::{SectorRange, disc_domains, plan_domain};

fn range(first: u32, last: u32) -> SectorRange {
    SectorRange { first, last }
}

#[test]
fn plan_splits_merges_and_isolates_angles() {
    let addresses = [
        (1, 1, 0, 9),
        (1, 2, 10, 19),
        (1, 3, 20, 29), // timestamps do not continue from v1c2
        (2, 1, 30, 39), // new VOB ID
        (2, 1, 30, 39), // duplicate C_ADT entry
        (2, 2, 45, 49), // sector gap
        (3, 1, 50, 59), // angle block, not interleaved
        (3, 2, 60, 69),
        (4, 1, 70, 74), // interleaved angle block
        (4, 2, 75, 79),
        (4, 1, 80, 84),
        (4, 2, 85, 89),
        (5, 1, 90, 95),  // never played by a PGC
        (9, 9, 100, 90), // reversed: skipped
    ];
    let cells = [
        (1, 1, false),
        (1, 2, false),
        (1, 3, false),
        (2, 1, false),
        (2, 2, false),
        (3, 1, true),
        (3, 2, true),
        (4, 1, true),
        (4, 2, true),
    ];
    let mut probe = |_: &_, next: &dvd_parser::vob::PlannedCell| next.cell_id != 3;
    let plan = plan_domain(title_domain(&addresses, &cells), &mut probe);

    let names: Vec<&str> = plan.segments.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "vts1t-v1-c1..2",
            "vts1t-v1-c3..3",
            "vts1t-v2-c1..1",
            "vts1t-v2-c2..2",
            "vts1t-v3-c1..1",
            "vts1t-v3-c2..2",
            "vts1t-v4-c1..1",
            "vts1t-v4-c2..2",
            "vts1t-v5-c1..1",
        ]
    );
    let routed: Vec<bool> = plan.segments.iter().map(|s| s.routed).collect();
    assert_eq!(
        routed,
        [false, false, false, false, false, false, true, true, false]
    );
    assert_eq!(plan.spans.len(), 8, "the interleaved pair shares one span");
    let interleaved = &plan.spans[6];
    assert!(interleaved.routed);
    assert_eq!(interleaved.ranges, [range(70, 89)]);
    assert_eq!(interleaved.segments, [6, 7]);
    assert_eq!(
        plan.spans[0].ranges,
        [range(0, 19)],
        "merged cells read as one range"
    );

    let v4c1 = &plan.segments[6].cells[0];
    assert_eq!(v4c1.ranges, [range(70, 74), range(80, 84)]);
    assert!(v4c1.angle && v4c1.referenced);
    assert_eq!(
        plan.segments[2].cells[0].ranges,
        [range(30, 39)],
        "duplicate merged"
    );
    let unplayed = &plan.segments[8].cells[0];
    assert!(!unplayed.referenced && unplayed.presentation.is_none());
    assert!(plan.segments[0].cells[0].presentation.is_some());
    assert_eq!(plan.warnings.len(), 1, "reversed C_ADT entry reported");

    // Every unique cell is in exactly one segment.
    let mut all: Vec<(u16, u8)> = plan
        .segments
        .iter()
        .flat_map(|s| s.cells.iter().map(|c| (c.vob_id, c.cell_id)))
        .collect();
    let count = all.len();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), count);
    assert_eq!(count, 10);
}

#[test]
fn fixture_disc_domains_and_plan() {
    let disc = parse_disc(&MemorySource(fixture_files())).unwrap();
    let domains = disc_domains(&disc);
    let ids: Vec<&str> = domains.iter().map(|d| d.domain.as_str()).collect();
    assert_eq!(ids, ["vmgm", "vts1m", "vts1t"]);
    assert_eq!(domains[2].kind, VobSetKind::VtsTitle(1));
    assert_eq!(
        domains[2].subpicture_languages.get(&1).map(String::as_str),
        Some("fr")
    );
    let mut always = |_: &_, _: &_| true;
    let plan = plan_domain(domains[2].clone(), &mut always);
    assert_eq!(plan.segments.len(), 1);
    assert_eq!(plan.segments[0].name, "vts1t-v1-c1..2");
    assert_eq!(plan.spans[0].ranges, [range(0, 3)]);
}
