//! The window's advanced choices: switching encoders keeps each encoder's
//! own options, the Extra options text round-trips, and a test result only
//! counts for the settings it was made for.

use std::collections::BTreeMap;

use dvd_packer_gui::advanced_choices::{
    StashedChoices, TestState, extra_problems, extra_text_of, reset, set_bitrate_mode,
    set_extra_text, switch_encoder,
};
use dvd_transcode::{Deinterlace, VideoCodec, VideoSettings};

fn video(codec: VideoCodec) -> VideoSettings {
    VideoSettings {
        codec,
        quality: 24,
        preset: codec.default_preset().to_owned(),
        ten_bit: false,
        deinterlace: Deinterlace::Off,
        upscale: false,
        advanced: BTreeMap::new(),
    }
}

#[test]
fn switching_encoder_and_back_keeps_each_encoders_own_choices() {
    let mut v = video(VideoCodec::HevcNvenc);

    let mut stash = BTreeMap::new();
    v.advanced.insert("tune".into(), "ll".into());
    v.advanced.insert("bframes".into(), "5".into());
    set_extra_text(&mut v, "x=1");
    let mut extra = extra_text_of(&v);

    switch_encoder(&mut v, &mut extra, &mut stash, VideoCodec::SvtAv1);
    assert_eq!(v.codec, VideoCodec::SvtAv1);
    assert!(
        v.advanced.is_empty(),
        "a new encoder starts with no options"
    );
    assert!(extra.is_empty());
    v.advanced.insert("film-grain".into(), "20".into());

    switch_encoder(&mut v, &mut extra, &mut stash, VideoCodec::HevcNvenc);
    assert_eq!(v.advanced.get("tune").map(String::as_str), Some("ll"));
    assert_eq!(v.advanced.get("bframes").map(String::as_str), Some("5"));
    assert_eq!(extra, "x=1");

    switch_encoder(&mut v, &mut extra, &mut stash, VideoCodec::SvtAv1);
    assert_eq!(v.advanced.get("film-grain").map(String::as_str), Some("20"));
    assert!(!v.advanced.contains_key("tune"));
}

#[test]
fn switching_to_the_same_encoder_changes_nothing() {
    let mut v = video(VideoCodec::X265);
    v.advanced.insert("tune".into(), "film".into());
    let mut extra = String::from("bf=2");
    let mut stash = BTreeMap::new();
    switch_encoder(&mut v, &mut extra, &mut stash, VideoCodec::X265);
    assert_eq!(v.advanced.len(), 1);
    assert_eq!(extra, "bf=2");
    assert!(stash.is_empty());
}

#[test]
fn extra_text_round_trips_and_bad_lines_are_reported_not_stored() {
    let mut v = video(VideoCodec::SvtAv1);
    let problems = set_extra_text(&mut v, "threads=4\nkeyint=5\nbf=2");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("line 2: keyint is refused"));
    assert_eq!(extra_text_of(&v), "bf=2\nthreads=4");
    assert_eq!(
        extra_problems(VideoCodec::SvtAv1, "threads=4\nkeyint=5"),
        ["line 2: keyint is refused: it changes where the keyframes go".to_owned()]
    );
}

#[test]
fn set_extra_text_replaces_only_extra_options() {
    let mut v = video(VideoCodec::SvtAv1);
    v.advanced.insert("film-grain".into(), "8".into());
    set_extra_text(&mut v, "threads=2");
    set_extra_text(&mut v, "bf=1");
    assert_eq!(v.advanced.get("film-grain").map(String::as_str), Some("8"));
    assert!(!v.advanced.contains_key("ffmpeg:threads"));
    assert_eq!(v.advanced.get("ffmpeg:bf").map(String::as_str), Some("1"));
}

#[test]
fn average_bitrate_mode_adds_and_removes_its_options() {
    let mut v = video(VideoCodec::X265);
    set_bitrate_mode(&mut v, true, "4000");
    assert_eq!(v.advanced.get("bitrate").map(String::as_str), Some("4000"));
    v.advanced.insert("maxrate".into(), "6000".into());
    set_bitrate_mode(&mut v, false, "4000");
    assert!(v.advanced.is_empty());
}

#[test]
fn reset_clears_options_and_extra_text() {
    let mut v = video(VideoCodec::X265);
    v.advanced.insert("tune".into(), "film".into());
    let mut extra = "bf=2".to_owned();
    reset(&mut v, &mut extra);
    assert!(v.advanced.is_empty());
    assert!(extra.is_empty());
}

#[test]
fn a_test_result_only_counts_for_the_settings_tested() {
    let tested = video(VideoCodec::SvtAv1);
    let state = TestState::Done {
        settings: tested.clone(),
        outcome: Ok(()),
    };
    assert_eq!(state.outcome_for(&tested), Some(&Ok(())));
    let mut changed = tested.clone();
    changed.advanced.insert("film-grain".into(), "8".into());
    assert_eq!(state.outcome_for(&changed), None);
    assert_eq!(TestState::Testing.outcome_for(&tested), None);
}

#[test]
fn stashed_choices_keep_the_extra_text_with_the_options() {
    let mut stash: BTreeMap<VideoCodec, StashedChoices> = BTreeMap::new();
    let mut v = video(VideoCodec::Vp9);
    let mut extra = "threads=2".to_owned();
    set_extra_text(&mut v, &extra);
    switch_encoder(&mut v, &mut extra, &mut stash, VideoCodec::SvtAv1);
    assert_eq!(stash[&VideoCodec::Vp9].extra_text, "threads=2");
    assert!(extra.is_empty());
}
