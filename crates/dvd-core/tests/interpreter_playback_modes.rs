//! Interpreter: random/shuffle PGCs with a seed, angle blocks, stills.

mod common;

use std::collections::BTreeSet;

use common::*;
use dvd_core::manifest::{BlockMode, BlockType, Manifest, PlaybackMode};
use dvd_core::vm::{Action, Event, Interpreter, Playback, StillTime};

fn single_pgc_disc(cells: u8, edit: impl FnOnce(&mut dvd_core::manifest::Pgc)) -> Manifest {
    let mut m = manifest(&["3002000000010000"]);
    let mut p = pgc("vts1t", 1, cells);
    edit(&mut p);
    add_title_pgc(&mut m, p);
    add_title(&mut m, 1, 1, 2, &[(1, 1)]);
    m
}

/// Every cell played from start to stop, with `seed`.
fn whole_run(m: Manifest, seed: u64) -> Vec<String> {
    let mut vm = Interpreter::new(m, seed);
    let mut cells = played(&vm.step(Event::Start));
    while vm.state().playback != Playback::Stopped {
        cells.extend(play_on(&mut vm, 1));
    }
    cells
}

#[test]
fn shuffle_plays_each_program_once_reproducibly() {
    let m = single_pgc_disc(6, |p| p.playback_mode = PlaybackMode::Shuffle(6));
    let order = whole_run(m.clone(), 1);
    assert_eq!(order.len(), 6, "{order:?}");
    assert_eq!(
        order.iter().collect::<BTreeSet<_>>().len(),
        6,
        "no repeats: {order:?}"
    );
    assert_eq!(whole_run(m.clone(), 1), order, "same seed, same order");
    let others: BTreeSet<Vec<String>> = (2..10).map(|seed| whole_run(m.clone(), seed)).collect();
    assert!(others.len() > 1, "different seeds give different orders");
}

#[test]
fn random_plays_the_given_number_of_programs() {
    let m = single_pgc_disc(3, |p| p.playback_mode = PlaybackMode::Random(5));
    let cells = whole_run(m.clone(), 3);
    assert_eq!(cells.len(), 5);
    assert!(cells.iter().all(|c| c.starts_with("vts1t/v1c")));
    assert_eq!(whole_run(m, 3), cells);
}

/// Cells: 1 normal, 2..3 an angle block (angle 1, angle 2), 4 normal.
fn angle_disc(fp_pre: &[&str]) -> Manifest {
    let mut m = single_pgc_disc(4, |p| {
        p.programs = vec![1];
        p.cells[1].block_mode = BlockMode::First;
        p.cells[2].block_mode = BlockMode::Last;
        p.cells[1].block_type = BlockType::Angle;
        p.cells[2].block_type = BlockType::Angle;
    });
    m.pgcs.get_mut("fp").unwrap().pre = cmds(fp_pre);
    m
}

#[test]
fn angle_block_plays_the_cell_of_the_current_angle() {
    let default = whole_run(angle_disc(&["3002000000010000"]), 0);
    assert_eq!(default, ["vts1t/v1c1", "vts1t/v1c2", "vts1t/v1c4"]);
    // SetSTN angle 2, then JumpTT 1.
    let second = whole_run(angle_disc(&["5100000000820000", "3002000000010000"]), 0);
    assert_eq!(second, ["vts1t/v1c1", "vts1t/v1c3", "vts1t/v1c4"]);
}

#[test]
fn command_loops_relinking_their_own_pgc_stop_within_one_event_budget() {
    // Title PGC pre-commands: g0 = 30000; g0 -= 1; if g0 != 0 Goto 2;
    // LinkPGCN 1 (itself). Each pass runs ~60k commands (under the per-list limit), forever.
    let m = single_pgc_disc(1, |p| {
        p.pre = cmds(&[
            "7100000075300000",
            "7400000000010000",
            "00b1000000000002",
            "2004000000000001",
        ]);
    });
    let started_at = std::time::Instant::now();
    let (vm, actions) = started(m.clone());
    assert!(started_at.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(actions.last(), Some(&Action::Stop), "{actions:?}");
    assert_eq!(vm.state().playback, Playback::Stopped);
    assert_eq!(started(m).1, actions, "the same point every time");
}

#[test]
fn angle_register_values_past_255_keep_the_first_cell_of_the_block() {
    // g0 = value; SetSTN angle = g0; JumpTT 1.
    for value in ["0100", "0101", "ffff"] {
        let set = format!("71000000{value}0000");
        let cells = whole_run(
            angle_disc(&[&set, "4100000000800000", "3002000000010000"]),
            0,
        );
        assert_eq!(cells, ["vts1t/v1c1", "vts1t/v1c2", "vts1t/v1c4"], "{value}");
    }
}

#[test]
fn angle_change_inside_a_block_switches_cell_at_the_same_offset() {
    let (mut vm, _) = started(angle_disc(&["3002000000010000"]));
    assert_eq!(play_on(&mut vm, 1), ["vts1t/v1c2"]);
    vm.set_cell_offset(1234);
    let actions = vm.step(Event::SetAngle(2));
    assert!(actions.contains(&Action::PlayCell {
        cell_ref: "vts1t/v1c3".into(),
        start_offset: 1234
    }));
    assert!(
        vm.step(Event::SetAngle(3)).is_empty(),
        "title has two angles"
    );
    assert_eq!(play_on(&mut vm, 1), ["vts1t/v1c4"]);
}

#[test]
fn cell_and_pgc_stills() {
    let m = single_pgc_disc(2, |p| {
        p.cells[0].still_time = 5;
        p.still_time = 255;
    });
    let (mut vm, _) = started(m);
    assert_eq!(
        vm.step(Event::CellEnd),
        [Action::Still(StillTime::Seconds(5))]
    );
    assert!(
        vm.step(Event::CellEnd).is_empty(),
        "no cell is playing during a still"
    );
    assert_eq!(played(&vm.step(Event::StillEnd)), ["vts1t/v1c2"]);
    // Last cell without its own still: the PGC still applies.
    assert_eq!(
        vm.step(Event::CellEnd),
        [Action::Still(StillTime::Infinite)]
    );
    assert_eq!(vm.step(Event::StillEnd), [Action::Stop]);
}
