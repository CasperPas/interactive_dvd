//! Events only a player runtime sends: button sets changing with cell time,
//! and time search inside the current PGC.

mod common;

use common::*;
use dvd_core::manifest::{Manifest, PgcEntry};
use dvd_core::vm::user_operations::uop;
use dvd_core::vm::{Action, Event};

/// Title 1 = PGC 1 with three cells; first play jumps to the root menu,
/// whose one cell carries two button sets (0..1 s and 1..2 s).
fn disc() -> Manifest {
    let mut m = manifest(&["3006000101830000"]);
    add_title_pgc(&mut m, pgc("vts1t", 1, 3));
    add_title(&mut m, 1, 1, 1, &[(1, 1), (1, 2), (1, 3)]);
    let mut root = pgc("vts1m", 1, 1);
    root.entry = Some(PgcEntry::Menu(3));
    add_menu_pgc(&mut m, "vts1m", root);
    let first = vec![button(1, false, [1, 1, 1, 1], "3003000000010000")];
    add_buttons(&mut m, "vts1m/v1c1", (0, 0), first);
    let second = vec![
        button(1, false, [2, 2, 2, 2], "3003000000010000"),
        button(2, false, [1, 1, 1, 1], "3003000000010000"),
    ];
    add_buttons(&mut m, "vts1m/v1c1", (2, 0), second);
    m.button_sets[0].to = 1.0;
    m.button_sets[1].from = 1.0;
    m.button_sets[1].to = 2.0;
    m
}

#[test]
fn button_set_change_shows_the_new_set_with_its_forced_select() {
    let (mut vm, start) = started(disc());
    assert!(start.contains(&Action::ShowButtons {
        set: 0,
        selected: 1
    }));
    let actions = vm.step(Event::ButtonSetChanged(Some(1)));
    assert_eq!(
        actions,
        [Action::ShowButtons {
            set: 1,
            selected: 2
        }]
    );
    // The set already shown and sets of other cells change nothing.
    assert!(vm.step(Event::ButtonSetChanged(Some(1))).is_empty());
    assert!(vm.step(Event::ButtonSetChanged(Some(7))).is_empty());
    assert_eq!(
        vm.step(Event::ButtonSetChanged(None)),
        [Action::HideButtons]
    );
    assert_eq!(vm.state().buttons, None);
}

#[test]
fn time_search_plays_the_target_cell_and_updates_the_chapter() {
    let (mut vm, _) = started(disc());
    vm.step(Event::ButtonActivate);
    let actions = vm.step(Event::TimeSearch {
        cell: 3,
        offset: 1500,
    });
    assert!(actions.contains(&Action::PlayCell {
        cell_ref: "vts1t/v1c3".into(),
        start_offset: 1500
    }));
    assert_eq!((vm.state().location.cell, vm.state().location.pgn), (3, 3));
    // Out of range cells are ignored.
    assert!(vm.step(Event::TimeSearch { cell: 9, offset: 0 }).is_empty());
}

#[test]
fn time_search_is_ignored_with_buttons_on_screen_or_when_prohibited() {
    let (mut vm, _) = started(disc());
    let search = Event::TimeSearch { cell: 1, offset: 0 };
    assert!(vm.step(search).is_empty(), "menu buttons are shown");

    let mut m = disc();
    m.pgcs.get_mut("vts1t/pgc1").unwrap().uops = 1 << uop::TIME_SEARCH;
    let (mut vm, _) = started(m);
    vm.step(Event::ButtonActivate);
    assert!(vm.step(search).is_empty(), "UOP 5 prohibits time search");
}
