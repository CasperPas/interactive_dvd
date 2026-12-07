//! Structure options (skipped titles and PGCs, first-play target), the
//! final manifest built from measured output facts, and its validation.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use dvd_core::manifest::*;

/// Title 1 = PGC 1 (2 cells), title 2 = PGC 2 (1 cell); first play jumps
/// to title 1; one menu PGC with a button set.
fn disc() -> Manifest {
    let mut m = manifest(&["3002000000010000"]);
    add_title_pgc(&mut m, pgc("vts1t", 1, 2));
    add_title_pgc(&mut m, pgc("vts1t", 2, 1));
    add_title(&mut m, 1, 1, 1, &[(1, 1), (1, 2)]);
    add_title(&mut m, 2, 2, 1, &[(2, 1)]);
    add_menu_pgc(&mut m, "vts1m", pgc("vts1m", 1, 1));
    add_buttons(
        &mut m,
        "vts1m/v1c1",
        (1, 0),
        vec![button(1, false, [1, 1, 1, 1], "3002000000020000")],
    );
    m.pgcs.get_mut(&title_pgc_key(1, 1)).expect("pgc 1").next = Some(title_pgc_key(1, 2));
    m
}

#[test]
fn skipping_a_title_removes_its_pgcs_and_keeps_numbering() {
    let mut m = disc();
    let opts = StructureOptions {
        skip_titles: vec![2],
        ..StructureOptions::default()
    };
    let removed = apply_structure(&mut m, &opts).expect("valid options");
    assert_eq!(removed, BTreeSet::from([title_pgc_key(1, 2)]));
    assert!(m.titles[1].skipped && m.titles[1].ptt.is_empty());
    assert_eq!(m.titles.len(), 2);
    assert_eq!(
        m.pgcs[&title_pgc_key(1, 1)].next,
        None,
        "link to a removed PGC is cleared"
    );
}

#[test]
fn invalid_structure_options_are_refused() {
    let skip_title = |t| StructureOptions {
        skip_titles: vec![t],
        ..StructureOptions::default()
    };
    assert_eq!(
        apply_structure(&mut disc(), &skip_title(3)),
        Err(StructureError::NoSuchTitle(3))
    );
    let skip_pgc = |k: String| StructureOptions {
        skip_pgcs: vec![k],
        ..StructureOptions::default()
    };
    assert!(matches!(
        apply_structure(&mut disc(), &skip_pgc(title_pgc_key(1, 1))),
        Err(StructureError::PgcCarriesChapters { ttn: 1, .. })
    ));
    assert!(apply_structure(&mut disc(), &skip_pgc(FIRST_PLAY_KEY.into())).is_err());
    let menu = menu_pgc_key("vts1m", 1, 1);
    let mut m = disc();
    apply_structure(&mut m, &skip_pgc(menu.clone())).expect("menu PGC without chapters");
    assert!(!m.pgcs.contains_key(&menu));
}

#[test]
fn first_play_targets_parse_and_retarget() {
    let t: FirstPlayTarget = "title:2".parse().expect("title target");
    assert_eq!(t, FirstPlayTarget::Title { ttn: 2 });
    assert!("menu:vmgm:title".parse::<FirstPlayTarget>().is_ok());
    assert!("menu:vts1:root".parse::<FirstPlayTarget>().is_ok());
    assert!("vmgm-pgc:3".parse::<FirstPlayTarget>().is_ok());
    assert!("menu:vts1:nonsense".parse::<FirstPlayTarget>().is_err());
    assert!("elsewhere".parse::<FirstPlayTarget>().is_err());

    let mut m = disc();
    let opts = StructureOptions {
        first_play: Some(t),
        ..StructureOptions::default()
    };
    apply_structure(&mut m, &opts).expect("title 2 exists");
    let fp = &m.pgcs[FIRST_PLAY_KEY];
    assert_eq!(fp.pre.len(), 1);
    assert_eq!(fp.pre[0], cmd("3002000000020000"), "JumpTT 2");
    let bad = StructureOptions {
        first_play: Some(FirstPlayTarget::Title { ttn: 9 }),
        ..StructureOptions::default()
    };
    assert!(matches!(
        apply_structure(&mut disc(), &bad),
        Err(StructureError::BadFirstPlay(_))
    ));
}

fn inputs() -> FinalizeInputs {
    let range = |start, end| TimelineRange { start, end };
    let mut tracks = BTreeMap::new();
    tracks.insert(
        "vts1t".to_owned(),
        DomainTracks {
            audio: [(0, 2)].into(),
            subpicture: BTreeMap::new(),
        },
    );
    let mut set = disc().button_sets.remove(0);
    set.buttons[0].rect = [0, 0, 719, 479];
    FinalizeInputs {
        timeline: [
            ("vts1m/v1c1".to_owned(), range(0.0, 0.5)),
            ("vts1t/v1c1".to_owned(), range(0.5, 10.0)),
            ("vts1t/v1c2".to_owned(), range(10.0, 20.0)),
            ("vts1t/v2c1".to_owned(), range(20.0, 30.0)),
        ]
        .into(),
        tracks,
        button_sets: vec![set],
        video: VideoInfo {
            track: 1,
            storage: [720, 480],
            dar: "16:9".into(),
            standard: "NTSC".into(),
        },
        overlays: [(
            "vts1m".to_owned(),
            OverlayPlacement {
                source: [720, 480],
                rect: [90, 0, 630, 480],
            },
        )]
        .into(),
    }
}

#[test]
fn finalize_places_button_sets_on_the_measured_timeline() {
    let mut nav = disc();
    nav.button_sets.clear();
    let m = finalize(nav, inputs());
    assert_eq!(m.timeline_unit, TimelineUnit::Seconds);
    assert_eq!(m.video.as_ref().map(|v| v.track), Some(1));
    assert_eq!(m.button_sets.len(), 1);
    let set = &m.button_sets[0];
    assert_eq!((set.from, set.to), (0.0, 0.5), "clipped to the cell length");
    assert_eq!(
        set.buttons[0].rect,
        [90, 0, 629, 479],
        "mapped into the pillarbox"
    );
    assert!(m.domains["vts1m"].overlay.is_some());
    assert!(m.domains["vts1t"].overlay.is_none());

    let mut unencoded = inputs();
    unencoded.timeline.remove("vts1m/v1c1");
    assert!(finalize(disc(), unencoded).button_sets.is_empty());
}

#[test]
fn validation_accepts_a_consistent_manifest_and_names_problems() {
    let m = finalize(disc(), inputs());
    let tracks = BTreeSet::from([1, 2]);
    let ctx = ValidationContext {
        overlay_names: None,
        track_numbers: Some(&tracks),
    };
    assert_eq!(validate(&m, &ctx), Vec::<String>::new());

    let mut broken = m.clone();
    broken.timeline.remove("vts1t/v1c2");
    broken.titles[1].ptt[0].pg = 4;
    let only_video = BTreeSet::from([1]);
    let issues = validate(
        &broken,
        &ValidationContext {
            overlay_names: None,
            track_numbers: Some(&only_video),
        },
    );
    let text = issues.join("\n");
    assert!(text.contains("vts1t/v1c2"), "{text}");
    assert!(text.contains("title 2 chapter 1"), "{text}");
    assert!(text.contains("track 2 is not in the file"), "{text}");
}

#[test]
fn only_the_exact_check_refuses_another_minor_version() {
    let mut m = finalize(disc(), inputs());
    m.format_version = "1.2".to_owned();
    let ctx = ValidationContext::default();
    assert_eq!(validate(&m, &ctx), ["format_version is \"1.2\""]);
    assert_eq!(validate_contents(&m, &ctx), Vec::<String>::new());
}

#[test]
fn a_pack_with_tracks_left_out_is_valid() {
    // The PGCs' stream maps still name the streams; the file and the track
    // map do not hold them.
    let mut m = finalize(disc(), inputs());
    assert!(m.pgcs.values().any(|p| !p.audio_map.is_empty()));
    m.tracks.clear();
    let only_video = BTreeSet::from([1]);
    let ctx = ValidationContext {
        overlay_names: None,
        track_numbers: Some(&only_video),
    };
    assert_eq!(validate(&m, &ctx), Vec::<String>::new());
}

#[test]
fn button_numbers_must_fit_the_highlight_register() {
    let ctx = ValidationContext::default();
    let valid = finalize(disc(), inputs());
    let issues_after = |change: fn(&mut ButtonSet)| {
        let mut m = valid.clone();
        change(&mut m.button_sets[0]);
        validate(&m, &ctx)
    };
    // Six bits: 63 is fine everywhere, even where no such button exists.
    let at_limit = issues_after(|s| {
        s.forced_select = 63;
        s.forced_action = 63;
        s.buttons[0].nav.up = 63;
        s.buttons = vec![s.buttons[0].clone(); 63];
    });
    assert_eq!(at_limit, Vec::<String>::new());
    let over: [fn(&mut ButtonSet); 5] = [
        |s| s.forced_select = 64,
        |s| s.forced_action = 64,
        |s| s.buttons[0].nav.right = 64,
        |s| s.buttons[0].id = 64,
        |s| s.buttons = vec![s.buttons[0].clone(); 64],
    ];
    for (n, change) in over.into_iter().enumerate() {
        let issues = issues_after(change);
        assert_eq!(issues.len(), 1, "case {n}: {issues:?}");
        assert!(issues[0].contains("the limit is 63"), "{issues:?}");
    }
}

#[test]
fn overlay_rectangles_scale_with_the_picture() {
    let p = OverlayPlacement {
        source: [352, 240],
        rect: [0, 0, 1920, 1080],
    };
    assert_eq!(p.map_rect([0, 0, 351, 239]), [0, 0, 1919, 1079]);
    assert_eq!(
        OverlayPlacement::identity(720, 576).map_rect([10, 20, 30, 40]),
        [10, 20, 30, 40]
    );
}
