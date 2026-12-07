//! Cell clock: seek and stop values, play-through, end detection.

use dvd_player::dvd::cell_clock::{CellClock, CellSpan, CellStart, END_MARGIN};

fn span(r: &str, start: f64, end: f64) -> CellSpan {
    CellSpan {
        cell_ref: r.to_owned(),
        start,
        end,
    }
}

#[test]
fn a_cell_start_seeks_to_its_start_and_stops_half_a_millisecond_early() {
    let mut clock = CellClock::default();
    let start = clock.begin(span("vts1t/v1c1", 4.067, 23.72), 0.0);
    assert_eq!(
        start,
        CellStart::Seek {
            to: 4.067,
            stop_at: 23.72 - END_MARGIN
        }
    );
    assert!(clock.awaiting_restart());
    assert_eq!(clock.relative(), None);
}

#[test]
fn a_start_offset_seeks_into_the_cell_but_never_past_its_stop() {
    let mut clock = CellClock::default();
    let CellStart::Seek { to, .. } = clock.begin(span("a", 10.0, 20.0), 2.5) else {
        panic!("expected a seek");
    };
    assert!((to - 12.5).abs() < 1e-9);
    let CellStart::Seek { to, stop_at } = clock.begin(span("a", 10.0, 20.0), 99.0) else {
        panic!("expected a seek");
    };
    assert_eq!(to, stop_at);
}

#[test]
fn eof_at_the_cell_tail_ends_the_cell_once() {
    let mut clock = CellClock::default();
    clock.begin(span("a", 10.0, 20.0), 0.0);
    clock.on_restart();
    assert!(!clock.on_eof(false, Some(15.0)));
    assert!(clock.on_eof(true, Some(19.967)));
    assert!(clock.ended());
    assert!(!clock.on_eof(true, Some(19.967)), "reported once");
}

#[test]
fn eof_counts_only_after_the_seek_completed() {
    let mut clock = CellClock::default();
    clock.begin(span("a", 10.0, 20.0), 0.0);
    // Still seeking: no end whatever mpv says.
    assert!(!clock.on_eof(true, Some(25.0)));
    clock.on_restart();
    // Before the cell (a stale position): not this cell's end.
    assert!(!clock.on_eof(true, Some(3.0)));
    assert!(!clock.ended());
}

#[test]
fn an_early_video_end_reports_the_time_left_in_the_cell() {
    // A menu cell holding one frame: mpv reaches `end` right after it.
    let mut clock = CellClock::default();
    clock.begin(span("vts1m/v1c1", 0.467, 0.867), 0.0);
    clock.on_restart();
    assert!(clock.on_eof(true, Some(0.467)));
    let rest = clock.remaining().expect("cell");
    assert!((rest - (0.4 - END_MARGIN)).abs() < 1e-9, "{rest}");
}

#[test]
fn play_through_moves_the_stop_to_the_next_adjacent_cell() {
    let mut clock = CellClock::default();
    clock.begin(span("c1", 24.187, 100.0), 0.0);
    clock.on_restart();
    let next = span("c2", 100.0, 200.0);
    assert_eq!(
        clock.set_play_through(Some(next.clone())),
        Some(200.0 - END_MARGIN)
    );
    assert!(!clock.on_time(99.9));
    assert!(
        !clock.on_eof(true, Some(99.99)),
        "eof does not end a played-through cell"
    );
    assert!(
        clock.on_time(100.0),
        "the next cell's first frame ends the cell"
    );
    assert!(!clock.on_time(100.1));
    // The VM starts the next cell: mpv just continues.
    assert_eq!(
        clock.begin(next, 0.0),
        CellStart::Continue {
            stop_at: 200.0 - END_MARGIN
        }
    );
    assert!(!clock.awaiting_restart());
}

#[test]
fn jumping_to_the_armed_next_cell_mid_cell_still_seeks() {
    // Next chapter while the current cell plays: no crossing happened.
    let mut clock = CellClock::default();
    clock.begin(span("c1", 0.0, 100.0), 0.0);
    clock.on_restart();
    let next = span("c2", 100.0, 200.0);
    clock.set_play_through(Some(next.clone()));
    clock.on_time(25.0);
    assert!(matches!(
        clock.begin(next, 0.0),
        CellStart::Seek { to: 100.0, .. }
    ));
    assert!(clock.awaiting_restart());
}

#[test]
fn disarming_play_through_stops_at_the_cell_end_and_seeks_on() {
    let mut clock = CellClock::default();
    clock.begin(span("c1", 0.0, 100.0), 0.0);
    clock.on_restart();
    let next = span("c2", 100.0, 200.0);
    assert_eq!(
        clock.set_play_through(Some(next.clone())),
        Some(200.0 - END_MARGIN)
    );
    // The stop moves back to the current cell's own end.
    assert_eq!(clock.set_play_through(None), Some(100.0 - END_MARGIN));
    // Even if mpv is a frame past it already, that is not a crossing; the
    // cell ends when mpv stops, and the next cell starts with a seek.
    assert!(!clock.on_time(100.01));
    assert!(clock.on_eof(true, Some(100.01)));
    assert!(matches!(
        clock.begin(next, 0.0),
        CellStart::Seek { to: 100.0, .. }
    ));
}

#[test]
fn a_non_adjacent_next_cell_is_not_played_through() {
    let mut clock = CellClock::default();
    clock.begin(span("c1", 0.0, 10.0), 0.0);
    assert_eq!(
        clock.set_play_through(Some(span("c9", 50.0, 60.0))),
        Some(10.0 - END_MARGIN)
    );
    assert!(clock.play_through().is_none());
}

#[test]
fn relative_time_is_clamped_to_the_cell() {
    let mut clock = CellClock::default();
    clock.begin(span("a", 10.0, 20.0), 0.0);
    clock.on_restart();
    clock.on_time(12.25);
    assert_eq!(clock.relative(), Some(2.25));
    clock.on_time(9.0);
    assert_eq!(clock.relative(), Some(0.0));
}
