//! Button set collection from HLI status sequences: none, new, unchanged
//! and commands-only changes, merging of repeated identical HLI, and
//! conversion to cell-relative seconds.

use dvd_parser::model::Command;
use dvd_parser::vob::{ButtonSetCollector, Highlight, Pci, PciButton};

fn highlight(status: u8, start: u32, end: u32, cmd_tag: u8) -> Highlight {
    let button = PciButton {
        color_group: 1,
        x_start: 10,
        x_end: 20,
        y_start: 30,
        y_end: 40,
        auto_action: false,
        up: 1,
        down: 1,
        left: 1,
        right: 1,
        command: Command([0x30, 0x02, 0, 0, 0, 0x01, 0, cmd_tag]),
    };
    Highlight {
        status,
        start_ptm: start,
        end_ptm: end,
        button_select_end_ptm: 0,
        group_count: 1,
        group_display_types: [4, 0, 0],
        button_offset: 0,
        button_count: 1,
        numeric_select_count: 0,
        forced_select: 0,
        forced_action: 0,
        buttons: vec![button],
        groups: vec![vec![button]],
        color_table: [[0; 2]; 3],
    }
}

fn vobu(start: u32, hl: Option<Highlight>) -> Pci {
    Pci {
        nav_pack_sector: 0,
        vobu_start_ptm: start,
        vobu_end_ptm: start + 45_000,
        highlight: hl,
    }
}

#[test]
fn status_sequence_yields_time_ranged_sets() {
    let base = 900_000; // cell starts at 10 s
    let mut c = ButtonSetCollector::new(1, 2);
    let mut sets = Vec::new();
    let feed = [
        vobu(base, None), // no HLI yet
        vobu(
            base + 45_000,
            Some(highlight(1, base + 45_000, u32::MAX, 1)),
        ), // new
        vobu(
            base + 90_000,
            Some(highlight(2, base + 45_000, u32::MAX, 1)),
        ), // unchanged
        vobu(
            base + 135_000,
            Some(highlight(1, base + 45_000, u32::MAX, 1)),
        ), // repeated new, identical
        vobu(
            base + 180_000,
            Some(highlight(3, base + 180_000, u32::MAX, 2)),
        ), // commands changed
        vobu(base + 225_000, None), // highlight removed
        vobu(
            base + 270_000,
            Some(highlight(1, base + 270_000, base + 300_000, 3)),
        ), // ends early
    ];
    for pci in &feed {
        sets.extend(c.vobu(pci));
    }
    sets.extend(c.finish(base + 315_000));
    let ranges: Vec<(f64, f64, u8)> = sets
        .iter()
        .map(|s| (s.from, s.to, s.highlight.buttons[0].command.0[7]))
        .collect();
    assert_eq!(ranges, [(0.5, 2.0, 1), (2.0, 2.5, 2), (3.0, 10.0 / 3.0, 3)]);
    assert!(sets.iter().all(|s| (s.vob_id, s.cell_id) == (1, 2)));
    assert_eq!(sets[0].start_ptm, base + 45_000);
}

#[test]
fn unchanged_status_without_open_set_starts_one_and_hli_before_cell_is_clipped() {
    let mut c = ButtonSetCollector::new(1, 1);
    assert!(
        c.vobu(&vobu(9000, Some(highlight(2, 0, u32::MAX, 1))))
            .is_none()
    );
    let set = c.finish(18_000).expect("set from status-2 data");
    assert_eq!((set.from, set.to), (0.0, 0.1));
    let mut empty = ButtonSetCollector::new(1, 1);
    assert!(empty.finish(1000).is_none());
}
