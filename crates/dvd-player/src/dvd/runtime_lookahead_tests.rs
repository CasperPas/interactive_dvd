//! Play-through prediction on a VM alone (no mpv): armed for a plain next
//! cell, never while time alone can change what the VM does.

use std::sync::Arc;

use dvd_core::manifest::Manifest;
use dvd_core::vm::Event;
use serde_json::json;

use super::runtime::DvdRuntime;
use super::track_selector::TrackSelector;

/// A runtime playing cell 1 of a two-cell title; `commands` (hex) run first.
fn playing_after(commands: &[&str]) -> DvdRuntime {
    let pgc = |domain: &str, pre: &[&str], cells: &[&str]| {
        json!({
            "number": 1, "domain": domain, "entry": null, "parental_mask": 0,
            "playback_mode": "sequential", "next": null, "prev": null, "goup": null,
            "still_time": 0, "uops": 0, "audio_map": {}, "subpicture_map": {}, "palette": [],
            "programs": if cells.is_empty() { vec![] } else { vec![1] },
            "pre": pre.iter().map(|c| json!({ "raw": c })).collect::<Vec<_>>(),
            "post": [], "cell_cmds": [],
            "cells": cells.iter().map(|c| json!({
                "ref": c, "still_time": 0, "cmd": 0,
                "block_mode": "normal", "block_type": "none"
            })).collect::<Vec<_>>(),
        })
    };
    let jump_to_title_1 = "3002000000010000";
    let first_play = [commands, &[jump_to_title_1]].concat();
    let cells = ["vts1t/v1c1", "vts1t/v1c2"];
    let manifest: Manifest = serde_json::from_value(json!({
        "format_version": "1.1", "timeline_unit": "seconds", "first_play_pgc": "fp",
        "timeline": {
            "vts1t/v1c1": { "start": 0.0, "end": 10.0 },
            "vts1t/v1c2": { "start": 10.0, "end": 20.0 }
        },
        "tracks": {}, "domains": { "vts1t": { "wide": true } },
        "titles": [{ "ttn": 1, "vts": 1, "vts_ttn": 1, "angles": 1,
                     "ptt": [{ "pgc": "vts1t/pgc1", "pg": 1 }] }],
        "pgcs": { "fp": pgc("fp", &first_play, &[]), "vts1t/pgc1": pgc("vts1t", &[], &cells) },
        "button_sets": []
    }))
    .expect("manifest");
    let mut runtime = DvdRuntime::new(Arc::new(manifest), 0, TrackSelector::default(), None);
    runtime.vm.step(Event::Start);
    assert_eq!(runtime.vm.state().location.cell, 1);
    runtime
}

#[test]
fn a_plain_next_cell_is_predicted() {
    let next = playing_after(&[]).lookahead().expect("next cell");
    assert_eq!(next.cell_ref, "vts1t/v1c2");
}

#[test]
fn a_running_counter_or_navigation_timer_suppresses_the_prediction() {
    // SetGPRMMD: GPRM 1 counts up from 10; SetNVTMR: 30 s, then PGC 3.
    for command in ["5300000a00810000", "5200001e00030000"] {
        assert_eq!(playing_after(&[command]).lookahead(), None, "{command}");
    }
}

#[test]
fn prediction_returns_when_the_counter_and_timer_are_off_again() {
    for commands in [
        ["5300000a00810000", "5300000000010000"],
        ["5200001e00030000", "5200000000000000"],
    ] {
        assert!(playing_after(&commands).lookahead().is_some());
    }
}
