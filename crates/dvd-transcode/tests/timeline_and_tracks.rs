//! Timeline placement, cell measurement, audio track plans with silence,
//! VobSub index merging and output frame geometry.

use std::collections::BTreeMap;

use dvd_core::manifest::OverlayPlacement;
use dvd_parser::vob::ElementaryStream;
use dvd_transcode::Deinterlace;
use dvd_transcode::audio_track_plan::plan_audio_tracks;
use dvd_transcode::frame_geometry::{FrameGeometry, SourceFrame};
use dvd_transcode::segment_encoder::{EncodedAudio, EncodedSegment};
use dvd_transcode::timeline_builder::{Placement, measure_cells, video_concat_list};
use dvd_transcode::vobsub_pair::{SubtitlePiece, merge_idx};

/// A segment of `domain` whose video runs `start..end` (source clock),
/// with cells starting at `cells` and AC3 stream 0 when `audio` is set.
fn segment(
    name: &str,
    domain: &str,
    start: f64,
    end: f64,
    cells: &[f64],
    audio: Option<f64>,
) -> EncodedSegment {
    EncodedSegment {
        name: name.into(),
        domain: domain.into(),
        settings: String::new(),
        video_file: format!("enc/{name}.video.mkv"),
        video_start: start,
        video_end: end,
        keyframes: cells.to_vec(),
        nav_start: start,
        nav_end: end,
        cells: cells
            .iter()
            .enumerate()
            .map(|(i, &t)| (format!("{name}/c{}", i + 1), t))
            .collect(),
        audio: audio
            .map(|a| EncodedAudio {
                stream: ElementaryStream::Ac3(0),
                file: format!("enc/{name}.ac3-0.mka"),
                start: a,
                end: end + 0.02,
                codec: "ac3".into(),
                sample_rate: 48_000,
                channel_layout: "stereo".into(),
                sample_fmt: "fltp".into(),
            })
            .into_iter()
            .collect(),
    }
}

fn three_segments() -> Vec<EncodedSegment> {
    vec![
        segment("t1", "vts1t", 0.3, 10.3, &[0.3, 5.3], Some(0.3)),
        segment("m1", "vts1m", 0.234, 0.7, &[0.234], None),
        segment("t2", "vts1t", 1.0, 3.5, &[1.0], Some(1.012)),
    ]
}

#[test]
fn segments_are_placed_end_to_end_in_milliseconds() {
    let segs = three_segments();
    let p = Placement::plan(&segs);
    assert_eq!(p.offsets_ms, vec![0, 10_000, 10_466]);
    assert_eq!(p.end(), 12.966);
    let list = video_concat_list(&segs);
    assert!(list.starts_with("ffconcat version 1.0\n"));
    assert!(list.contains("file '../enc/m1.video.mkv'\ninpoint 0.234\nduration 0.466\n"));
}

#[test]
fn cells_are_measured_on_joined_keyframes() {
    let segs = three_segments();
    let p = Placement::plan(&segs);
    let keys = [0.0, 5.0, 7.5, 10.0, 10.466];
    let t = measure_cells(&segs, &p, &keys).expect("all keyframes present");
    assert_eq!(t.len(), 4);
    let range = |k: &str| (t[k].start, t[k].end);
    assert_eq!(range("t1/c1"), (0.0, 5.0));
    assert_eq!(range("t1/c2"), (5.0, 10.0));
    assert_eq!(range("m1/c1"), (10.0, 10.466));
    assert_eq!(range("t2/c1"), (10.466, 12.966));
    let err = measure_cells(&segs, &p, &[0.0, 10.0, 10.466]).expect_err("missing keyframe");
    assert!(err.contains("t1/c2"), "{err}");
}

#[test]
fn first_cell_anchored_at_the_first_frame_starts_the_segment() {
    // A disc that starts off the frame grid: the first cell's NAV start
    // (0.3003 s, where its audio begins) has no video frame, so the
    // encoder anchored the cell at the segment's first frame (0.234 s).
    // The cell still starts the segment on the joined timeline, and the
    // audio keeps its offset from the first frame.
    let segs = vec![segment(
        "t1",
        "vts1t",
        0.234,
        10.434,
        &[0.234, 5.234],
        Some(0.3003),
    )];
    let p = Placement::plan(&segs);
    let t = measure_cells(&segs, &p, &[0.0, 5.0]).expect("all keyframes present");
    assert_eq!((t["t1/c1"].start, t["t1/c1"].end), (0.0, 5.0));
    assert_eq!((t["t1/c2"].start, t["t1/c2"].end), (5.0, 10.2));
    let plans = plan_audio_tracks(&segs, &p);
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].joins[0].0, 0.0);
    assert!((plans[0].joins[0].1 - 0.0663).abs() < 1e-9);
}

#[test]
fn audio_tracks_join_pieces_and_pad_gaps_and_tail() {
    let segs = three_segments();
    let p = Placement::plan(&segs);
    let plans = plan_audio_tracks(&segs, &p);
    assert_eq!(plans.len(), 1);
    let a = &plans[0];
    assert_eq!(a.stem, "a-vts1t-ac3-0");
    assert_eq!(a.start, 0.0);
    // The menu segment between the two pieces is silence; nothing trails.
    assert_eq!(a.silence_seconds, 0.466);
    assert_eq!(a.trailing_silence, 0.0);
    assert!(a.list.contains(
        "file '../enc/t1.ac3-0.mka'\ninpoint 0.300000\noutpoint 10.300000\nduration 10.000\n"
    ));
    assert!(
        a.list.contains(
            "file 'a-vts1t-ac3-0.silence.mka'\ninpoint 0\noutpoint 0.466\nduration 0.466\n"
        )
    );
    assert_eq!(a.joins.len(), 2);
    assert_eq!(a.joins[1].0, 10.466);
    assert!((a.joins[1].1 - 0.012).abs() < 1e-9);
}

#[test]
fn audio_ending_before_the_timeline_gets_trailing_silence() {
    let mut segs = three_segments();
    segs.swap(1, 2);
    let p = Placement::plan(&segs);
    let a = &plan_audio_tracks(&segs, &p)[0];
    assert_eq!(a.trailing_silence, 0.466);
}

#[test]
fn vobsub_indexes_are_shifted_and_rebased() {
    let header = "# VobSub index file, v7\nsize: 720x480\npalette: 000000, ffffff\n";
    let first = SubtitlePiece {
        idx: format!("{header}id: en, index: 0\ntimestamp: 00:00:01:000, filepos: 000000000\n"),
        sub_len: 0x800,
        shift: 0.0,
    };
    let second = SubtitlePiece {
        idx: "palette: 000000, ff0000\ntimestamp: 00:00:59:500, filepos: 000000000\n".into(),
        sub_len: 0x800,
        shift: 61.25,
    };
    let (idx, warnings) = merge_idx(&[first, second]).expect("valid");
    assert!(idx.starts_with("# VobSub index file, v7\n"));
    assert!(idx.contains("timestamp: 00:00:01:000, filepos: 000000000\n"));
    assert!(idx.contains("timestamp: 00:02:00:750, filepos: 000000800\n"));
    assert_eq!(idx.matches("palette:").count(), 1);
    assert_eq!(warnings.len(), 1);
    let bad = SubtitlePiece {
        idx: "timestamp: 1:2, filepos: 0\n".into(),
        sub_len: 0,
        shift: 0.0,
    };
    assert!(merge_idx(&[bad]).is_err());
}

#[test]
fn mixed_aspect_discs_pillarbox_four_by_three_domains() {
    let domains: BTreeMap<String, SourceFrame> = [
        (
            "vmgm".to_owned(),
            SourceFrame {
                width: 720,
                height: 480,
                wide: false,
            },
        ),
        (
            "vts1t".to_owned(),
            SourceFrame {
                width: 720,
                height: 480,
                wide: true,
            },
        ),
        (
            "vts1m".to_owned(),
            SourceFrame {
                width: 352,
                height: 240,
                wide: true,
            },
        ),
    ]
    .into();
    let g = FrameGeometry::plan(&domains, false);
    assert_eq!((g.output, g.wide, g.dar()), ([720, 480], true, "16:9"));
    assert_eq!(g.placements["vmgm"].rect, [90, 0, 630, 480]);
    assert_eq!(g.placements["vts1t"], OverlayPlacement::identity(720, 480));
    assert_eq!(
        g.filter("vmgm", Deinterlace::Bwdif),
        "bwdif=mode=send_frame:deint=interlaced,scale=540:480:flags=lanczos,pad=720:480:90:0:black,setdar=16/9"
    );
    assert_eq!(g.filter("vts1t", Deinterlace::Off), "setdar=16/9");
    assert_eq!(
        g.filter("vts1m", Deinterlace::Off),
        "scale=720:480:flags=lanczos,setdar=16/9"
    );
    // Button rectangles follow the picture: the 4:3 menu's full width maps
    // into the pillarbox.
    assert_eq!(
        g.placements["vmgm"].map_rect([0, 0, 719, 479]),
        [90, 0, 629, 479]
    );
    let up = FrameGeometry::plan(&domains, true);
    assert_eq!(up.output, [1920, 1080]);
    assert_eq!(
        up.placements["vts1m"].map_rect([176, 120, 351, 239]),
        [960, 540, 1919, 1079]
    );
}
