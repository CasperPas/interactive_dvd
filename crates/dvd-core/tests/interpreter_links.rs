//! Interpreter: one test per link type and per jump/call type.

mod common;

use common::*;
use dvd_core::manifest::{Manifest, PgcEntry};
use dvd_core::vm::registers::sprm;
use dvd_core::vm::{Action, Domain, Event, Interpreter};

/// Title 1: PGC 1 with cells 1..4 in programs [1, 3]; next/prev/goup are
/// PGCs 2/3/4 (one cell each); title 2 is PGC 2. VMGM title menu and VTS 1
/// root menu exist; the root menu's cell command is RSM.
fn disc() -> Manifest {
    let mut m = manifest(&["3002000000010000"]);
    let mut main = pgc("vts1t", 1, 4);
    main.programs = vec![1, 3];
    main.next = Some("vts1t/pgc2".into());
    main.prev = Some("vts1t/pgc3".into());
    main.goup = Some("vts1t/pgc4".into());
    main.post = cmds(&["7100000100010000"]);
    add_title_pgc(&mut m, main);
    for n in 2..=4 {
        add_title_pgc(&mut m, pgc("vts1t", n, 1));
    }
    add_title(&mut m, 1, 1, 1, &[(1, 1), (1, 2)]);
    add_title(&mut m, 2, 2, 1, &[(2, 1)]);
    let mut title_menu = pgc("vmgm", 1, 1);
    title_menu.entry = Some(PgcEntry::Menu(2));
    add_menu_pgc(&mut m, "vmgm", title_menu);
    let mut root = pgc("vts1m", 1, 1);
    root.entry = Some(PgcEntry::Menu(3));
    root.cell_cmds = cmds(&["2001000000000010"]);
    root.cells[0].cmd = 1;
    add_menu_pgc(&mut m, "vts1m", root);
    m
}

/// Plays to the end of cell 3 of title 1, whose cell command is `command`;
/// returns the VM and the actions of that cell end.
fn after_cell_3(command: &str) -> (Interpreter, Vec<Action>) {
    let mut m = disc();
    let p = m.pgcs.get_mut("vts1t/pgc1").unwrap();
    p.cell_cmds = cmds(&[command]);
    p.cells[2].cmd = 1;
    let (mut vm, _) = started(m);
    assert_eq!(play_on(&mut vm, 2), ["vts1t/v1c2", "vts1t/v1c3"]);
    let actions = vm.step(Event::CellEnd);
    (vm, actions)
}

fn next_cell(command: &str) -> Vec<String> {
    played(&after_cell_3(command).1)
}

#[test]
fn link_sub_instructions() {
    let cases = [
        ("2001000000000001", "vts1t/v1c3"), // LinkTopC
        ("2001000000000002", "vts1t/v1c4"), // LinkNextC
        ("2001000000000003", "vts1t/v1c2"), // LinkPrevC
        ("2001000000000005", "vts1t/v1c3"), // LinkTopPG
        ("2001000000000006", "vts1t/v2c1"), // LinkNextPG past the last program -> next PGC
        ("2001000000000007", "vts1t/v1c1"), // LinkPrevPG
        ("2001000000000009", "vts1t/v1c1"), // LinkTopPGC
        ("200100000000000a", "vts1t/v2c1"), // LinkNextPGC
        ("200100000000000b", "vts1t/v3c1"), // LinkPrevPGC
        ("200100000000000c", "vts1t/v4c1"), // LinkGoUpPGC
        ("200100000000000d", "vts1t/v2c1"), // LinkTailPGC: post-commands, then next
    ];
    for (command, expected) in cases {
        assert_eq!(next_cell(command), [expected], "{command}");
    }
    let (vm, _) = after_cell_3("200100000000000d");
    assert_eq!(gprm(&vm, 1), 1, "tail runs the post-commands");
}

#[test]
fn link_no_link_sets_the_button_and_continues() {
    let (vm, actions) = after_cell_3("2001000000000800");
    assert_eq!(played(&actions), ["vts1t/v1c4"]);
    assert_eq!(vm.state().registers.button(), 2);
}

#[test]
fn link_instructions_with_targets() {
    assert_eq!(next_cell("2004000000000004"), ["vts1t/v4c1"]); // LinkPGCN 4
    assert_eq!(next_cell("2005000000000002"), ["vts1t/v1c3"]); // LinkPTTN 2
    assert_eq!(next_cell("2007000000000004"), ["vts1t/v1c4"]); // LinkCN 4
    let (vm, actions) = after_cell_3("2006000000000c01"); // LinkPGN 1, button 3
    assert_eq!(played(&actions), ["vts1t/v1c1"]);
    assert_eq!(vm.state().registers.button(), 3);
}

#[test]
fn resume_without_information_stops() {
    let (_, actions) = after_cell_3("2001000000000010");
    assert_eq!(actions, [Action::Stop]);
}

#[test]
fn title_jumps_use_chapter_lookup() {
    let (vm, actions) = after_cell_3("3003000000020000"); // JumpVTS_TT 2
    assert_eq!(played(&actions), ["vts1t/v2c1"]);
    assert_eq!(
        (
            sprm(&vm, sprm::TTN),
            sprm(&vm, sprm::VTS_TTN),
            sprm(&vm, sprm::TT_PGCN)
        ),
        (2, 2, 2)
    );
    // JumpVTS_PTT 1:2 -> PGC 1 program 2 -> its first cell (3).
    let (vm, actions) = after_cell_3("3005000200010000");
    assert_eq!(played(&actions), ["vts1t/v1c3"]);
    assert_eq!((sprm(&vm, sprm::PTTN), vm.state().location.pgn), (2, 2));
}

#[test]
fn system_space_jumps() {
    assert_eq!(next_cell("3006000000000000"), ["vts1t/v1c1"]); // JumpSS FP (runs JumpTT 1 again)
    assert_eq!(next_cell("3006000000420000"), ["vmgm/v1c1"]); // JumpSS VMGM title menu
    assert_eq!(next_cell("3006000101830000"), ["vts1m/v1c1"]); // JumpSS VTSM root
    assert_eq!(next_cell("3006000100c00000"), ["vmgm/v1c1"]); // JumpSS VMGM PGC 1
    let (vm, _) = after_cell_3("3006000000420000");
    assert_eq!(vm.state().location.domain, Domain::VmgMenu);
}

#[test]
fn call_ss_saves_resume_and_rsm_returns() {
    // CallSS VTSM root menu, resume at the current cell.
    let (mut vm, actions) = after_cell_3("3008000000830000");
    assert_eq!(played(&actions), ["vts1m/v1c1"]);
    let saved = vm.state().resume.expect("resume information saved");
    assert_eq!(
        (saved.vts, saved.pgcn, saved.cell, saved.offset),
        (1, 1, 3, 0)
    );
    // The menu cell's command is RSM: back to title cell 3 from its start.
    let actions = vm.step(Event::CellEnd);
    assert_eq!(
        actions
            .iter()
            .find(|a| matches!(a, Action::PlayCell { .. })),
        Some(&Action::PlayCell {
            cell_ref: "vts1t/v1c3".into(),
            start_offset: 0
        })
    );
    assert_eq!(vm.state().location.domain, Domain::VtsTitle);
    assert_eq!(sprm(&vm, sprm::PTTN), 2);
}
