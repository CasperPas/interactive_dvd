//! Stream choice outside titles: logical stream 0 whatever SPRM 1/2 say,
//! physical stream 0 when the menu PGC lists none (libdvdnav rule).

mod common;

use common::*;
use dvd_core::manifest::{Manifest, PgcEntry};
use dvd_core::vm::{Action, Event, StreamSelection};

/// First play jumps to the VTS 1 root menu (one cell).
fn menu_disc(lists_streams: bool) -> Manifest {
    let mut m = manifest(&["3006000101830000"]);
    add_title_pgc(&mut m, pgc("vts1t", 1, 1));
    add_title(&mut m, 1, 1, 1, &[(1, 1)]);
    let mut root = pgc("vts1m", 1, 1);
    root.entry = Some(PgcEntry::Menu(3));
    if !lists_streams {
        root.audio_map.clear();
        root.subpicture_map.clear();
    }
    add_menu_pgc(&mut m, "vts1m", root);
    m
}

#[test]
fn menu_without_stream_lists_plays_stream_zero() {
    let (vm, start) = started(menu_disc(false));
    let expected = StreamSelection {
        audio: Some(0),
        subpicture: Some(0),
        sub_visible: true,
    };
    assert_eq!(vm.stream_selection(), expected);
    assert!(start.contains(&Action::SelectStreams(expected)));
}

#[test]
fn menu_ignores_the_audio_register() {
    let (mut vm, _) = started(menu_disc(true));
    assert_eq!(vm.stream_selection().audio, Some(0));
    vm.step(Event::SetAudio(1));
    assert_eq!(sprm(&vm, 1), 1, "SPRM 1 still records the choice");
    assert_eq!(vm.stream_selection().audio, Some(0));
}
