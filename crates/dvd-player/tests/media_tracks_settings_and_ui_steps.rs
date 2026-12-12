//! mpv track and chapter lists, the remembered volume file, and the script
//! steps that drive the on-screen controls.

use std::time::Duration;

use dvd_player::input::keymap::TrackKind;
use dvd_player::mpv::media_tracks::{parse_chapter_list, parse_track_list};
use dvd_player::player_settings::{PlayerSettings, load, save};
use dvd_player::script::{ScriptInput, ScriptStep, parse_script};
use dvd_player::ui::backdrop_blur::BackdropMode;

#[test]
fn track_list_keeps_audio_and_subtitles_with_labels() {
    let json = r#"[
        {"id":1,"type":"video","codec":"hevc","selected":true},
        {"id":1,"type":"audio","lang":"en","codec":"ac3","demux-channel-count":2,"selected":true,"src-id":2},
        {"id":2,"type":"audio","title":"VTS 2 titles audio 0 (AC3 2ch, en)","selected":false},
        {"id":1,"type":"sub","external":true,"title":"dropped.srt","selected":true}
    ]"#;
    let tracks = parse_track_list(json).expect("parses");
    assert_eq!(tracks.len(), 3, "the video track is skipped");
    assert_eq!(tracks[0].kind, TrackKind::Audio);
    assert_eq!(tracks[0].label(), "en (ac3 2 ch)");
    assert_eq!(tracks[0].src_id, Some(2));
    assert_eq!(tracks[1].label(), "VTS 2 titles audio 0 (AC3 2ch, en)");
    assert_eq!(tracks[2].kind, TrackKind::Sub);
    assert_eq!(tracks[2].label(), "dropped.srt [file]");
    assert!(tracks[2].selected);
}

#[test]
fn chapter_list_gives_sorted_start_times() {
    let json = r#"[{"title":"b","time":25.5},{"title":"a","time":0.0},{"time":71.0}]"#;
    assert_eq!(
        parse_chapter_list(json).expect("parses"),
        vec![0.0, 25.5, 71.0]
    );
    assert!(parse_chapter_list("not json").is_err());
}

#[test]
fn settings_round_trip_and_fall_back_to_defaults() {
    let dir = std::env::temp_dir().join(format!("idvd-settings-test-{}", std::process::id()));
    let path = dir.join("nested").join("player.json");
    assert_eq!(load(&path), PlayerSettings::default(), "missing file");
    let s = PlayerSettings {
        volume: 85.0,
        muted: true,
        seek_scope: dvd_player::dvd::seek_guard::SeekScope::Program,
    };
    save(&path, &s).expect("saves");
    assert_eq!(load(&path), s);
    // A settings file written before the seek scope existed loads as Pgc.
    std::fs::write(&path, br#"{"volume": 85.0, "muted": true}"#).expect("writes");
    assert_eq!(
        load(&path).seek_scope,
        dvd_player::dvd::seek_guard::SeekScope::Pgc
    );
    std::fs::write(&path, b"{ broken").expect("writes");
    assert_eq!(load(&path), PlayerSettings::default(), "unreadable file");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn control_steps_parse() {
    let text = "pointer 0.5 0.25\nclick-control audio-menu-item-1\nscroll -3 0\nscroll 0 2 shift\n\
                measure-frames 2000\nbackdrop flat\n";
    let script = parse_script("ui", text).expect("parses");
    let steps: Vec<_> = script.steps.iter().map(|l| l.step.clone()).collect();
    assert_eq!(
        steps[0],
        ScriptStep::Input(ScriptInput::Pointer { fx: 0.5, fy: 0.25 })
    );
    assert_eq!(
        steps[1],
        ScriptStep::Input(ScriptInput::ClickControl("audio-menu-item-1".into()))
    );
    assert_eq!(
        steps[2],
        ScriptStep::Input(ScriptInput::Scroll {
            x: -3.0,
            y: 0.0,
            shift: false
        })
    );
    assert_eq!(
        steps[3],
        ScriptStep::Input(ScriptInput::Scroll {
            x: 0.0,
            y: 2.0,
            shift: true
        })
    );
    assert_eq!(
        steps[4],
        ScriptStep::MeasureFrames(Duration::from_millis(2000))
    );
    assert_eq!(steps[5], ScriptStep::Backdrop(BackdropMode::Flat));
    assert!(parse_script("x", "backdrop shiny").is_err());
    assert!(
        parse_script("x", "pointer 1.5 0").is_err(),
        "fractions only"
    );
}
