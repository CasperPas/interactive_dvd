//! Scenario parsing, the generic scenario set, the scenario runner and the
//! JSONL trace line format.

mod common;

use std::sync::Arc;

use common::*;
use dvd_core::manifest::{Manifest, PgcEntry};
use dvd_core::trace::{Step, TraceLine, normalise, parse_scenario, run_scenario};
use dvd_core::vm::{Event, MenuKind};

/// First play -> VTS 1 root menu (one cell, infinite still, two buttons:
/// JumpVTS_TT 1 and Exit); title 1 has two cells.
fn disc() -> Manifest {
    let mut m = manifest(&["3006000101830000"]);
    add_title_pgc(&mut m, pgc("vts1t", 1, 2));
    add_title(&mut m, 1, 1, 1, &[(1, 1), (1, 2)]);
    let mut root = pgc("vts1m", 1, 1);
    root.entry = Some(PgcEntry::Menu(3));
    root.cells[0].still_time = 255;
    add_menu_pgc(&mut m, "vts1m", root);
    let buttons = vec![
        button(1, false, [2, 2, 1, 1], "3003000000010000"),
        button(2, false, [1, 1, 2, 2], "3001000000000000"),
    ];
    add_buttons(&mut m, "vts1m/v1c1", (0, 0), buttons);
    m
}

#[test]
fn generic_scenarios_parse() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scenarios");
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let scenario = parse_scenario(&name, &text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            scenario.steps[0].step,
            Step::Event(Event::Start),
            "{name} starts with start"
        );
        names.push(name);
    }
    names.sort();
    let expected = [
        "activate_each_button",
        "first_play",
        "menu_call_and_resume",
        "next_prev_chapter",
        "play_title",
        "root_menu",
    ];
    assert_eq!(names, expected);
}

#[test]
fn disc_scenarios_parse() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/disc_scenarios");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let scenario = parse_scenario(&name, &std::fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(scenario.steps[0].step, Step::Event(Event::Start), "{name}");
    }
}

#[test]
fn scenario_syntax_and_errors() {
    let s = parse_scenario(
        "x",
        "# comment\nstart\n\nmenu root   # trailing\nselect 3\nsubpicture 64\n",
    )
    .unwrap();
    let steps: Vec<_> = s.steps.iter().map(|s| (s.line, s.step)).collect();
    assert_eq!(
        steps,
        [
            (2, Step::Event(Event::Start)),
            (4, Step::Event(Event::MenuCall(MenuKind::Root))),
            (5, Step::Event(Event::ButtonSelect(3))),
            (6, Step::Event(Event::SetSubpicture(64))),
        ]
    );
    for bad in [
        "jump 3",
        "select",
        "select x",
        "menu lunch",
        "start now",
        "for-each-button\nfor-each-button",
    ] {
        assert!(parse_scenario("bad", bad).is_err(), "{bad:?} must fail");
    }
    let err = parse_scenario("bad", "start\nselect 999").unwrap_err();
    assert_eq!(err.line, 2);
}

#[test]
fn for_each_button_runs_once_per_button() {
    let scenario = parse_scenario(
        "each",
        "start\nwait-buttons\nfor-each-button\nactivate\nwait-cell-end",
    )
    .unwrap();
    let runs = run_scenario(&Arc::new(disc()), &scenario, 0, false);
    let labels: Vec<_> = runs.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["each.b1", "each.b2"]);
    assert!(runs.iter().all(|r| r.error.is_none()));
    let last = |i: usize| runs[i].lines.last().unwrap().clone();
    assert_eq!((last(0).domain.as_str(), last(0).celln), ("vtst", 2));
    assert_eq!(last(1).domain, "stop");
}

#[test]
fn unmet_wait_ends_the_run_with_an_error() {
    let scenario =
        parse_scenario("t", "start\nwait-buttons\nselect 2\nactivate\nwait-title").unwrap();
    let runs = run_scenario(&Arc::new(disc()), &scenario, 0, false);
    assert_eq!(
        runs[0].error.as_deref(),
        Some("line 5: stopped before a title cell")
    );
}

#[test]
fn trace_lines_have_exactly_the_contract_fields() {
    let scenario = parse_scenario("t", "start\nwait-cell-end\nselect 1\nactivate").unwrap();
    let run = &run_scenario(&Arc::new(disc()), &scenario, 0, true)[0];
    let mut text = Vec::new();
    for line in &run.lines {
        line.write_jsonl(&mut text).unwrap();
    }
    let text = String::from_utf8(text).unwrap();
    let first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let keys: Vec<_> = first.as_object().unwrap().keys().cloned().collect();
    let mut expected = [
        "domain",
        "vts",
        "pgcn",
        "pgn",
        "celln",
        "button",
        "still",
        "audio",
        "subpicture",
        "angle",
        "gprm",
    ];
    expected.sort();
    let mut keys_sorted = keys.clone();
    keys_sorted.sort();
    assert_eq!(keys_sorted, expected);
    assert!(text.starts_with(
        r#"{"domain":"vtsm","vts":1,"pgcn":1,"pgn":1,"celln":1,"button":1,"still":0,"#
    ));
    assert!(text.lines().any(|l| l.contains(r#""still":255"#)));

    // Normalising drops gprm and collapses repeats (PlayCell + ShowButtons).
    let normal = normalise(&text).unwrap();
    assert!(normal.len() < run.lines.len());
    assert!(normal.iter().all(|l| l.gprm.is_none()));
    assert!(normal.windows(2).all(|w| w[0] != w[1]));
    let parsed: TraceLine = serde_json::from_str(r#"{"domain":"stop","vts":0,"pgcn":0,"pgn":0,"celln":0,"button":0,"still":0,"audio":-1,"subpicture":-1,"angle":0,"extra":1}"#).unwrap();
    assert_eq!(parsed.domain, "stop");
}
