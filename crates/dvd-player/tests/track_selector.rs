//! Manifest TrackNumbers to mpv track ids.

mod common;

use common::manifest_with_timeline;
use dvd_core::manifest::{DomainTracks, VideoInfo};
use dvd_core::vm::StreamSelection;
use dvd_player::dvd::track_selector::{TrackChoice, TrackKind, TrackSelector};

/// mpv's track list for a file with video 1, audio 2 and 3, subtitle 4
/// under the libavformat demuxer (`src-id` 0, `ff-index` = entry order).
const LAVF_TRACKS: &str = r#"[
  {"id":1,"type":"video","src-id":0,"ff-index":0},
  {"id":1,"type":"audio","src-id":0,"ff-index":1},
  {"id":2,"type":"audio","src-id":0,"ff-index":2},
  {"id":1,"type":"sub","src-id":0,"ff-index":3}
]"#;

#[test]
fn ff_index_maps_through_the_entry_order() {
    let t = TrackSelector::from_track_list(LAVF_TRACKS, &[1, 2, 3, 4]).expect("json");
    assert_eq!(t.id(TrackKind::Video, 1), Some(1));
    assert_eq!(t.id(TrackKind::Audio, 2), Some(1));
    assert_eq!(t.id(TrackKind::Audio, 3), Some(2));
    assert_eq!(t.id(TrackKind::Sub, 4), Some(1));
    // Entries stored out of number order.
    let t = TrackSelector::from_track_list(LAVF_TRACKS, &[4, 3, 2, 1]).expect("json");
    assert_eq!(t.id(TrackKind::Video, 4), Some(1));
    assert_eq!(t.id(TrackKind::Sub, 1), Some(1));
}

#[test]
fn a_non_zero_src_id_is_the_track_number() {
    // mpv's own Matroska demuxer.
    let json =
        r#"[{"id":5,"type":"audio","src-id":3,"ff-index":0},{"id":1,"type":"video","src-id":1}]"#;
    let t = TrackSelector::from_track_list(json, &[9]).expect("json");
    assert_eq!(t.id(TrackKind::Audio, 3), Some(5));
    assert_eq!(t.id(TrackKind::Video, 1), Some(1));
    assert_eq!(t.id(TrackKind::Audio, 9), None);
}

#[test]
fn choice_follows_the_domain_and_the_vm_streams() {
    let mut m = manifest_with_timeline(&[]);
    m.video = Some(VideoInfo {
        track: 1,
        storage: [720, 480],
        dar: "16:9".into(),
        standard: "ntsc".into(),
    });
    m.tracks.insert(
        "vts2t".into(),
        DomainTracks {
            audio: [(0, 3)].into(),
            subpicture: [(0, 4)].into(),
        },
    );
    let t = TrackSelector::from_track_list(LAVF_TRACKS, &[1, 2, 3, 4]).expect("json");
    assert_eq!(t.video(&m), Some(1));
    let shown = StreamSelection {
        audio: Some(0),
        subpicture: Some(0),
        sub_visible: true,
    };
    assert_eq!(
        t.choose(&m, "vts2t", &shown),
        TrackChoice {
            audio: Some(2),
            sub: Some(1),
            forced_only: false
        }
    );
    let hidden = StreamSelection {
        sub_visible: false,
        ..shown
    };
    assert!(t.choose(&m, "vts2t", &hidden).forced_only);
    // A domain without tracks (or a stream it lacks) selects nothing.
    let none = t.choose(&m, "vts1t", &shown);
    assert_eq!((none.audio, none.sub), (None, None));
}
