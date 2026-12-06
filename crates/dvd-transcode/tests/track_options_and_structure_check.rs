//! Per-track options (codec overrides, left-out tracks), the IFO track
//! catalog and the early structure check. The catalog and structure check
//! run on the first corpus disc and are skipped unless `IDVD_CORPUS` is set.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

use dvd_core::manifest::{FirstPlayTarget, StructureOptions};
use dvd_parser::vob::ElementaryStream;
use dvd_transcode::extract::SegmentRecord;
use dvd_transcode::matroska_mux::TrackKind;
use dvd_transcode::track_options::{check_track_options, parse_track_codec};
use dvd_transcode::{
    AudioCodec, AudioSettings, EventSender, PackEvent, TranscodeError, check_structure,
    track_catalog,
};

fn record(
    domain: &str,
    streams: serde_json::Value,
    subpictures: serde_json::Value,
) -> SegmentRecord {
    serde_json::from_value(serde_json::json!({
        "name": format!("{domain}-v1-c1..1"), "domain": domain, "file": "x.vob",
        "routed": false, "cells": [], "streams": streams, "sectors_written": 1,
        "sectors_skipped": 0, "origin_ptm": null, "subpictures": subpictures,
        "button_sets": [], "warnings": []
    }))
    .expect("segment record shape")
}

#[test]
fn track_codec_overrides_pick_per_stream() {
    let mut a = AudioSettings::default();
    a.track_codecs
        .insert("vts1t/audio/1".into(), AudioCodec::Opus);
    a.track_codecs
        .insert("vts2t/audio/0".into(), AudioCodec::Aac);
    assert_eq!(
        a.codec_for("vts1t", ElementaryStream::Ac3(0)),
        AudioCodec::Copy
    );
    assert_eq!(
        a.codec_for("vts1t", ElementaryStream::Ac3(1)),
        AudioCodec::Opus
    );
    assert_eq!(
        a.codec_for("vts1t", ElementaryStream::Lpcm(0)),
        AudioCodec::Flac
    );
    let only_vts1t = a.for_domain("vts1t");
    assert_eq!(only_vts1t.track_codecs.len(), 1);
    assert!(a.for_domain("vts1m").track_codecs.is_empty());
    // No override: the fingerprint JSON stays what it was before overrides existed.
    let json = serde_json::to_string(&AudioSettings::default()).expect("serializes");
    assert!(!json.contains("track_codecs"), "{json}");
    assert_eq!(
        parse_track_codec("vts1t/audio/0=aac"),
        Ok(("vts1t/audio/0".to_owned(), AudioCodec::Aac))
    );
    assert!(parse_track_codec("vts1t/audio/0").is_err());
    assert!(parse_track_codec("vts1t/audio/0=mp3").is_err());
    assert!(AudioCodec::allowed_for(true).contains(&AudioCodec::Flac));
    assert!(!AudioCodec::allowed_for(true).contains(&AudioCodec::Copy));
    assert!(!AudioCodec::allowed_for(false).contains(&AudioCodec::Flac));
}

#[test]
fn track_option_check_refuses_bad_codecs_and_warns_on_unknown_tags() {
    let r = record(
        "vts1t",
        serde_json::json!([{ "type": "ac3", "number": 0 }, { "type": "lpcm", "number": 1 }]),
        serde_json::json!([{ "stream": 0, "idx": "a.idx", "sub": "a.sub", "entries": 1, "language": null }]),
    );
    let (tx, rx) = channel();
    let events = EventSender::new(tx);
    let mut a = AudioSettings::default();
    a.track_codecs
        .insert("vts1t/audio/1".into(), AudioCodec::Copy);
    let err = check_track_options(&[&r], &a, &BTreeSet::new(), &events);
    assert!(matches!(err, Err(TranscodeError::Settings(m)) if m.contains("LPCM")));
    a.track_codecs.clear();
    a.track_codecs
        .insert("vts1t/audio/0".into(), AudioCodec::Opus);
    let exclude: BTreeSet<String> = ["vts1t/subpicture/0", "vts9t/audio/0"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    check_track_options(&[&r], &a, &exclude, &events).expect("valid options");
    drop(events);
    let warnings: Vec<String> = rx
        .iter()
        .filter_map(|e| match e {
            PackEvent::Warning(w) => Some(w),
            _ => None,
        })
        .collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("vts9t/audio/0"));
}

fn first_disc() -> Option<PathBuf> {
    let root = std::env::var_os("IDVD_CORPUS")?;
    let mut discs: Vec<PathBuf> = std::fs::read_dir(Path::new(&root))
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.join("VIDEO_TS").is_dir())
        .collect();
    discs.sort();
    discs.into_iter().next()
}

#[test]
fn corpus_catalog_and_structure_check() {
    let Some(path) = first_disc() else {
        eprintln!("IDVD_CORPUS not set or empty; skipped");
        return;
    };
    let disc = dvd_parser::open_and_parse(&path).expect("parses");
    let catalog = track_catalog(&disc);
    assert!(catalog.iter().any(|t| t.kind == TrackKind::Audio));
    let tags: BTreeSet<&str> = catalog.iter().map(|t| t.tag.as_str()).collect();
    assert_eq!(tags.len(), catalog.len(), "tags are unique");
    let plain = check_structure(&disc, &StructureOptions::default()).expect("no options apply");
    assert!(plain.removed_pgcs.is_empty());
    assert!(plain.problems.is_empty(), "{:?}", plain.problems);
    let skip_two = StructureOptions {
        skip_titles: vec![2],
        first_play: Some(FirstPlayTarget::Title { ttn: 1 }),
        ..StructureOptions::default()
    };
    let check = check_structure(&disc, &skip_two).expect("valid options");
    assert!(!check.removed_pgcs.is_empty());
    let bad = StructureOptions {
        skip_titles: vec![200],
        ..StructureOptions::default()
    };
    assert!(check_structure(&disc, &bad).is_err());
}
