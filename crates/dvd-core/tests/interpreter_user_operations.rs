//! Interpreter: menu call with resume, chapter skip, buttons, UOPs, timer,
//! stream changes.

mod common;

use common::*;
use dvd_core::manifest::{Manifest, PgcEntry};
use dvd_core::vm::registers::sprm;
use dvd_core::vm::user_operations::uop;
use dvd_core::vm::{Action, Direction, Domain, Event, MenuKind, StreamSelection};

/// Title 1 = PGC 1 with three one-cell programs, next = PGC 2. VTS 1 root
/// menu: one cell with an infinite still and three buttons.
fn disc() -> Manifest {
    let mut m = manifest(&["3002000000010000"]);
    let mut main = pgc("vts1t", 1, 3);
    main.next = Some("vts1t/pgc2".into());
    add_title_pgc(&mut m, main);
    add_title_pgc(&mut m, pgc("vts1t", 2, 1));
    add_title(&mut m, 1, 1, 1, &[(1, 1), (1, 2), (1, 3)]);
    let mut root = pgc("vts1m", 1, 1);
    root.entry = Some(PgcEntry::Menu(3));
    root.cells[0].still_time = 255;
    add_menu_pgc(&mut m, "vts1m", root);
    let buttons = vec![
        button(1, false, [3, 2, 1, 1], "3003000000010000"), // JumpVTS_TT 1
        button(2, false, [1, 3, 2, 2], "2001000000000010"), // RSM
        button(3, false, [2, 1, 3, 3], "7100000100070000"), // g1 = 7 (no link)
    ];
    add_buttons(&mut m, "vts1m/v1c1", (0, 0), buttons);
    m
}

#[test]
fn menu_call_saves_position_and_resume_returns_to_it() {
    let (mut vm, _) = started(disc());
    play_on(&mut vm, 1);
    vm.set_cell_offset(777);
    let actions = vm.step(Event::MenuCall(MenuKind::Root));
    assert_eq!(played(&actions), ["vts1m/v1c1"]);
    assert!(actions.contains(&Action::ShowButtons {
        set: 0,
        selected: 1
    }));
    assert_eq!(vm.state().location.domain, Domain::VtsMenu);
    let saved = vm.state().resume.unwrap();
    assert_eq!((saved.cell, saved.offset, saved.sprm[3]), (2, 777, 2));

    let actions = vm.step(Event::Resume);
    assert!(actions.contains(&Action::PlayCell {
        cell_ref: "vts1t/v1c2".into(),
        start_offset: 777
    }));
    assert!(actions.contains(&Action::HideButtons));
    assert_eq!(
        (sprm(&vm, sprm::PTTN), vm.state().location.domain),
        (2, Domain::VtsTitle)
    );
    // Resume in a title does nothing.
    assert!(vm.step(Event::Resume).is_empty());
}

#[test]
fn chapter_skip_moves_between_programs_and_pgcs() {
    let (mut vm, _) = started(disc());
    assert_eq!(played(&vm.step(Event::NextChapter)), ["vts1t/v1c2"]);
    assert_eq!(played(&vm.step(Event::NextChapter)), ["vts1t/v1c3"]);
    assert_eq!(played(&vm.step(Event::PrevChapter)), ["vts1t/v1c2"]);
    vm.step(Event::NextChapter);
    // Past the last program: the PGC's tail, then its next PGC.
    assert_eq!(played(&vm.step(Event::NextChapter)), ["vts1t/v2c1"]);
    // First program of a PGC without prev: nothing.
    assert!(vm.step(Event::PrevChapter).is_empty());
}

#[test]
fn button_navigation_selection_and_activation() {
    let (mut vm, _) = started(disc());
    vm.step(Event::MenuCall(MenuKind::Root));
    assert_eq!(
        vm.step(Event::Direction(Direction::Down)),
        [Action::ShowButtons {
            set: 0,
            selected: 2
        }]
    );
    assert_eq!(
        vm.step(Event::Direction(Direction::Up)),
        [Action::ShowButtons {
            set: 0,
            selected: 1
        }]
    );
    assert_eq!(
        vm.step(Event::ButtonSelect(3)),
        [Action::ShowButtons {
            set: 0,
            selected: 3
        }]
    );
    assert!(vm.step(Event::ButtonSelect(9)).is_empty(), "no such button");
    // Button 3 only sets a register: no transfer.
    let actions = vm.step(Event::ButtonActivate);
    assert!(played(&actions).is_empty());
    assert_eq!(gprm(&vm, 1), 7);
    vm.step(Event::ButtonSelect(1));
    assert_eq!(played(&vm.step(Event::ButtonActivate)), ["vts1t/v1c1"]);
}

#[test]
fn prohibited_user_operations_are_ignored() {
    let mut m = disc();
    m.pgcs.get_mut("vts1t/pgc1").unwrap().uops = (1 << uop::ROOT_MENU) | (1 << uop::NEXT_PROGRAM);
    let (mut vm, _) = started(m);
    assert!(vm.step(Event::MenuCall(MenuKind::Root)).is_empty());
    assert!(vm.step(Event::NextChapter).is_empty());
    assert_eq!(vm.state().location.domain, Domain::VtsTitle);
    // A menu that is not prohibited still works (title menu does not exist).
    assert!(vm.step(Event::MenuCall(MenuKind::Title)).is_empty());
    // The menu prohibits button operations.
    let mut m = disc();
    m.pgcs.get_mut("vts1m/lu1/pgc1").unwrap().uops = 1 << uop::BUTTON;
    let (mut vm, _) = started(m);
    vm.step(Event::MenuCall(MenuKind::Root));
    assert!(vm.step(Event::ButtonSelect(2)).is_empty());
    assert!(vm.step(Event::ButtonActivate).is_empty());
}

#[test]
fn search_opt_in_ignores_search_uops_but_not_menu_uops() {
    let mut m = disc();
    m.pgcs.get_mut("vts1t/pgc1").unwrap().uops = (1 << uop::TIME_SEARCH)
        | (1 << uop::PREV_PROGRAM)
        | (1 << uop::NEXT_PROGRAM)
        | (1 << uop::ROOT_MENU);
    let (mut vm, _) = started(m);
    vm.set_ignore_search_uops(true);
    // Chapter skip and time search work despite their UOP bits...
    assert_eq!(played(&vm.step(Event::NextChapter)), ["vts1t/v1c2"]);
    assert_eq!(played(&vm.step(Event::PrevChapter)), ["vts1t/v1c1"]);
    assert_eq!(
        played(&vm.step(Event::TimeSearch { cell: 3, offset: 0 })),
        ["vts1t/v1c3"]
    );
    // ...but a menu call still follows the mask.
    assert!(vm.step(Event::MenuCall(MenuKind::Root)).is_empty());
}

#[test]
fn forced_select_forced_action_and_auto_action() {
    let mut m = disc();
    m.button_sets[0].forced_select = 2;
    let (mut vm, _) = started(m);
    let actions = vm.step(Event::MenuCall(MenuKind::Root));
    assert!(actions.contains(&Action::ShowButtons {
        set: 0,
        selected: 2
    }));

    let mut m = disc();
    m.button_sets[0].forced_action = 1; // JumpVTS_TT 1 at once
    let (mut vm, _) = started(m);
    assert_eq!(
        played(&vm.step(Event::MenuCall(MenuKind::Root))),
        ["vts1m/v1c1", "vts1t/v1c1"]
    );

    let mut m = disc();
    m.button_sets[0].buttons[0].auto_action = true;
    let (mut vm, _) = started(m);
    vm.step(Event::MenuCall(MenuKind::Root));
    vm.step(Event::ButtonSelect(3));
    assert_eq!(
        played(&vm.step(Event::Direction(Direction::Down))),
        ["vts1t/v1c1"]
    );
}

#[test]
fn activation_without_buttons_ends_a_still() {
    let mut m = disc();
    m.button_sets.clear();
    let (mut vm, _) = started(m);
    vm.step(Event::MenuCall(MenuKind::Root));
    assert_eq!(
        vm.step(Event::CellEnd),
        [Action::Still(dvd_core::vm::StillTime::Infinite)]
    );
    // Still ends; the menu PGC has no next: stop.
    assert_eq!(vm.step(Event::ButtonActivate), [Action::Stop]);
}

#[test]
fn navigation_timer_links_to_its_pgc() {
    // Title pre-commands: SetNVTMR 30 s -> PGC 2.
    let mut m = disc();
    m.pgcs.get_mut("vts1t/pgc1").unwrap().pre = cmds(&["5200001e00020000"]);
    let (mut vm, _) = started(m);
    assert_eq!(sprm(&vm, sprm::NAV_TIMER), 30);
    assert_eq!(played(&vm.step(Event::NavTimerExpired)), ["vts1t/v2c1"]);
    assert_eq!(sprm(&vm, sprm::NAV_TIMER), 0);
}

#[test]
fn audio_and_subpicture_changes_select_physical_streams() {
    let (mut vm, start) = started(disc());
    // 16:9 title, default SPRM 14 display mode pan-scan: the `panscan` stream.
    let initial = StreamSelection {
        audio: Some(0),
        subpicture: Some(3),
        sub_visible: false,
    };
    assert!(start.contains(&Action::SelectStreams(initial)));
    let audio = StreamSelection {
        audio: Some(1),
        ..initial
    };
    assert_eq!(vm.step(Event::SetAudio(1)), [Action::SelectStreams(audio)]);
    assert!(
        vm.step(Event::SetAudio(5)).is_empty(),
        "stream not in the PGC"
    );
    let shown = StreamSelection {
        sub_visible: true,
        ..audio
    };
    assert_eq!(
        vm.step(Event::SetSubpicture(0x40)),
        [Action::SelectStreams(shown)]
    );
}
