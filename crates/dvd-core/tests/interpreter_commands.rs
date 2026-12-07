//! Interpreter: one test per command family on synthetic manifests.

mod common;

use common::*;
use dvd_core::manifest::{Manifest, PgcEntry};
use dvd_core::vm::registers::sprm;
use dvd_core::vm::{Action, Event};

const JUMP_TT_1: &str = "3002000000010000";

/// First play runs `fp_pre`, then title 1 = VTS 1 PGC 1 (one cell) whose
/// pre-commands are `title_pre`.
fn disc(fp_pre: &[&str], title_pre: &[&str]) -> Manifest {
    let mut m = manifest(fp_pre);
    let mut p = pgc("vts1t", 1, 2);
    p.pre = cmds(title_pre);
    add_title_pgc(&mut m, p);
    add_title(&mut m, 1, 1, 1, &[(1, 1)]);
    m
}

#[test]
fn first_play_jump_tt_sets_title_registers() {
    let (vm, actions) = started(disc(&["7100000520000000", JUMP_TT_1], &[]));
    assert_eq!(played(&actions), ["vts1t/v1c1"]);
    assert_eq!(gprm(&vm, 5), 0x2000);
    let regs: Vec<u16> = [sprm::TTN, sprm::VTS_TTN, sprm::TT_PGCN, sprm::PTTN]
        .map(|n| sprm(&vm, n))
        .into();
    assert_eq!(regs, [1, 1, 1, 1]);
}

#[test]
fn set_family_arithmetic_saturates_and_guards_division() {
    let set_cmds = [
        "71000001000a0000",
        "7100000200030000",
        "6200000100020000", // g1=10, g2=3, swap
        "71000003ffff0000",
        "7300000300010000", // g3 = 65535 + 1 (saturates)
        "7100000400020000",
        "7400000400050000", // g4 = 2 - 5 (floors at 0)
        "71000005012c0000",
        "75000005012c0000", // g5 = 300 * 300 (saturates)
        "7100000600070000",
        "7600000600000000", // g6 = 7 / 0
        "7100000700070000",
        "7700000700030000", // g7 = 7 % 3
        "71000008000c0000",
        "79000008000a0000",
        "7a00000800010000",
        "7b00000800030000", // ((12 & 10) | 1) ^ 3
        "7800000900060000", // g9 = rnd(6)
        "6100000a00020000", // g10 = g2
        JUMP_TT_1,
    ];
    let (vm, _) = started(disc(&set_cmds, &[]));
    let values: Vec<u16> = (1..=8).map(|n| gprm(&vm, n)).collect();
    assert_eq!(values, [3, 10, 0xffff, 0, 0xffff, 0xffff, 1, 10]);
    assert!((1..=6).contains(&gprm(&vm, 9)));
    assert_eq!(gprm(&vm, 10), 10);
    let (again, _) = started(disc(&set_cmds, &[]));
    assert_eq!(
        gprm(&again, 9),
        gprm(&vm, 9),
        "rnd is reproducible with the same seed"
    );
}

#[test]
fn gprm_counter_mode_counts_reported_seconds() {
    let (mut vm, _) = started(disc(
        &["5300000a00810000", "7100000200050000", JUMP_TT_1],
        &[],
    ));
    assert!(vm.state().registers.is_counter(1));
    vm.advance_time(5);
    assert_eq!((gprm(&vm, 1), gprm(&vm, 2)), (15, 5));
}

#[test]
fn counters_and_the_navigation_timer_make_the_state_time_dependent() {
    let time_dependent = |commands: &[&str]| {
        let (vm, _) = started(disc(&[commands, &[JUMP_TT_1]].concat(), &[]));
        vm.state().registers.is_time_dependent()
    };
    let (counter_on, counter_off) = ("5300000a00810000", "5300000000010000");
    let (timer_on, timer_off) = ("5200001e00030000", "5200000000000000");
    assert!(!time_dependent(&[]));
    assert!(time_dependent(&[counter_on]));
    assert!(!time_dependent(&[counter_on, counter_off]));
    assert!(time_dependent(&[timer_on]));
    assert!(!time_dependent(&[timer_on, timer_off]));
}

#[test]
fn set_system_family_writes_its_sprms() {
    let fp = [
        "5100008182000000",
        "5200001e00030000",
        "5600000008000000",
        "5400000000050000",
        JUMP_TT_1,
    ];
    let (vm, _) = started(disc(&fp, &[]));
    let regs = [
        sprm::AUDIO,
        sprm::SUBPICTURE,
        sprm::NAV_TIMER,
        sprm::NAV_TIMER_PGCN,
        sprm::AUDIO_MIX,
    ]
    .map(|n| sprm(&vm, n));
    assert_eq!(regs, [1, 2, 30, 3, 5]);
    assert_eq!(vm.state().registers.button(), 2);
}

#[test]
fn goto_break_and_exit() {
    // Goto 3 skips line 2; Break ends the list before line 5; the cell plays.
    let title = [
        "0001000000000003",
        "7100000100010000",
        "7100000200020000",
        "0002000000000000",
        "7100000300030000",
    ];
    let (vm, actions) = started(disc(&[JUMP_TT_1], &title));
    assert_eq!((gprm(&vm, 1), gprm(&vm, 2), gprm(&vm, 3)), (0, 2, 0));
    assert_eq!(played(&actions), ["vts1t/v1c1"]);

    let (_, actions) = started(disc(&[JUMP_TT_1], &["3001000000000000"]));
    assert_eq!(actions.last(), Some(&Action::Stop));
    assert!(played(&actions).is_empty());
}

#[test]
fn compound_forms_order_condition_set_and_link() {
    // Cell 1's command decides what follows its end.
    let run = |cell_cmd: &str| {
        let mut m = disc(&[JUMP_TT_1], &[]);
        let p = m.pgcs.get_mut("vts1t/pgc1").unwrap();
        p.cell_cmds = cmds(&[cell_cmd]);
        p.cells[0].cmd = 1;
        let (mut vm, _) = started(m);
        let next = played(&vm.step(Event::CellEnd));
        (next, gprm(&vm, 1))
    };
    // Type 4: g1 = 5 first, then g1 == 5 holds -> LinkTopC replays cell 1.
    assert_eq!(run("91a1000500050001"), (vec!["vts1t/v1c1".to_owned()], 5));
    // Type 5: g1 == 6 fails -> neither set nor link; on to cell 2.
    assert_eq!(run("b1a1000600060001"), (vec!["vts1t/v1c2".to_owned()], 0));
    // Type 6: g1 == 6 fails -> no set, but LinkTopPGC runs anyway.
    assert_eq!(run("d1a1000600060009"), (vec!["vts1t/v1c1".to_owned()], 0));
    // Type 3 with condition and link (operands share bytes 6..7):
    // g2 (0) != 1 -> g1 = 5, LinkCN 1.
    assert_eq!(run("71b7020100050001"), (vec!["vts1t/v1c1".to_owned()], 5));
    // Type 2 system set with link: SetHL_BTNN then LinkPGCN 1.
    assert_eq!(run("5604000004000001"), (vec!["vts1t/v1c1".to_owned()], 0));
}

#[test]
fn parental_block_picks_the_pgc_admitted_by_the_fixed_level() {
    // SetTmpPML 3 (then Goto 0 = next line), JumpTT 1.
    let mut m = disc(&["0003000000000300", JUMP_TT_1], &[]);
    m.parental_masks = vec![vec![0, 0b0001], vec![0, 0b0010], vec![0, 0b0100]];
    m.pgcs.get_mut("vts1t/pgc1").unwrap().parental_mask = 0b0001;
    let mut alt = pgc("vts1t", 2, 1);
    alt.entry = Some(PgcEntry::Title(1));
    alt.parental_mask = 0b0100;
    add_title_pgc(&mut m, alt);
    let (vm, actions) = started(m);
    assert_eq!(sprm(&vm, sprm::PARENTAL_LEVEL), 3);
    assert_eq!(played(&actions), ["vts1t/v2c1"]);
}
