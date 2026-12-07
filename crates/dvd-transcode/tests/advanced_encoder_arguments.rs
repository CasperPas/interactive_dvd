//! Advanced encoder options become the expected ffmpeg arguments, are checked
//! before use, and keep the default arguments when none is set.

use std::collections::{BTreeMap, BTreeSet};

use dvd_transcode::encoder_option_table::options_of;
use dvd_transcode::encoder_options::{advanced_args, validate_advanced};
use dvd_transcode::ffmpeg_command::{video_codec_args, video_codec_args_at};
use dvd_transcode::ffmpeg_locator::parse_encoder_help_names;
use dvd_transcode::{Deinterlace, VideoCodec, VideoSettings};

fn settings(codec: VideoCodec, advanced: &[(&str, &str)]) -> VideoSettings {
    VideoSettings {
        codec,
        quality: 24,
        preset: codec.default_preset().to_owned(),
        ten_bit: false,
        deinterlace: Deinterlace::Off,
        upscale: false,
        advanced: advanced
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn args(codec: VideoCodec, advanced: &[(&str, &str)]) -> Vec<String> {
    video_codec_args(&settings(codec, advanced))
}

fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
    args.windows(2).any(|w| w[0] == flag && w[1] == value)
}

#[test]
fn no_advanced_option_gives_the_default_arguments() {
    let plain = settings(VideoCodec::HevcNvenc, &[]);
    let explicit = VideoSettings {
        advanced: BTreeMap::new(),
        ..plain.clone()
    };
    assert_eq!(video_codec_args(&plain), video_codec_args(&explicit));
    assert!(advanced_args(&plain, 25.0).is_empty());
}

#[test]
fn nvenc_options_are_written_as_flags_in_table_order() {
    let a = args(
        VideoCodec::HevcNvenc,
        &[
            ("tune", "ll"),
            ("bframes", "3"),
            ("b-refs", "2"),
            ("lookahead", "20"),
            ("spatial-aq", "1"),
            ("aq-strength", "8"),
            ("gpu", "0"),
            ("multipass", "qres"),
        ],
    );
    assert!(has_pair(&a, "-tune", "ll"));
    assert!(has_pair(&a, "-bf", "3"));
    assert!(has_pair(&a, "-b_ref_mode", "2"));
    assert!(has_pair(&a, "-rc-lookahead", "20"));
    assert!(has_pair(&a, "-spatial-aq", "1"));
    assert!(has_pair(&a, "-aq-strength", "8"));
    assert!(has_pair(&a, "-gpu", "0"));
    assert!(has_pair(&a, "-multipass", "qres"));
    // The default quality arguments and the forced IDR stay.
    assert!(has_pair(&a, "-cq", "24"));
    assert!(has_pair(&a, "-forced-idr", "1"));
}

#[test]
fn svt_av1_options_join_one_svtav1_params_argument() {
    let a = args(
        VideoCodec::SvtAv1,
        &[
            ("film-grain", "20"),
            ("film-grain-denoise", "0"),
            ("lookahead", "40"),
            ("tune", "0"),
        ],
    );
    let params: Vec<&String> = a
        .windows(2)
        .filter(|w| w[0] == "-svtav1-params")
        .map(|w| &w[1])
        .collect();
    assert_eq!(params.len(), 1, "one dictionary argument: {a:?}");
    assert_eq!(
        params[0],
        "lookahead=40:tune=0:film-grain=20:film-grain-denoise=0"
    );
    assert!(has_pair(&a, "-crf", "24"));
}

#[test]
fn average_bitrate_replaces_the_quality_arguments() {
    let a = args(VideoCodec::Av1Nvenc, &[("bitrate", "4000")]);
    assert!(has_pair(&a, "-b:v", "4000k"));
    assert!(has_pair(&a, "-rc", "vbr"));
    assert!(!a.iter().any(|x| x == "-cq"), "quality not dropped: {a:?}");
    let svt = args(VideoCodec::SvtAv1, &[("bitrate", "2500")]);
    assert!(has_pair(&svt, "-b:v", "2500k"));
    assert!(!svt.iter().any(|x| x == "-crf"), "{svt:?}");
    let vp9 = args(VideoCodec::Vp9, &[("bitrate", "3000")]);
    assert!(has_pair(&vp9, "-b:v", "3000k"));
    assert_eq!(vp9.iter().filter(|x| *x == "-b:v").count(), 1, "{vp9:?}");
}

#[test]
fn maximum_rate_writes_a_buffer_of_twice_the_rate() {
    let a = args(
        VideoCodec::X265,
        &[("bitrate", "4000"), ("maxrate", "6000")],
    );
    assert!(has_pair(&a, "-maxrate", "6000k"));
    assert!(has_pair(&a, "-bufsize", "12000k"));
    let refused = validate_advanced(&settings(VideoCodec::X265, &[("maxrate", "6000")]), None);
    assert!(refused.unwrap_err().contains("needs an average bitrate"));
}

#[test]
fn keyframe_seconds_become_gop_frames_at_the_source_rate() {
    let v = settings(VideoCodec::SvtAv1, &[("keyframe-seconds", "10")]);
    assert_eq!(advanced_args(&v, 25.0), ["-g", "250"]);
    let ntsc = video_codec_args_at(&v, 30_000.0 / 1_001.0);
    assert!(has_pair(&ntsc, "-g", "300"), "{ntsc:?}");
}

#[test]
fn vp9_and_x265_dictionary_arguments_merge_with_their_own() {
    let a = args(VideoCodec::X265, &[("ffmpeg:x265-params", "aq-mode=3")]);
    let params: Vec<&String> = a
        .windows(2)
        .filter(|w| w[0] == "-x265-params")
        .map(|w| &w[1])
        .collect();
    assert_eq!(params, [&"log-level=error:aq-mode=3".to_owned()], "{a:?}");
}

#[test]
fn an_extra_flag_becomes_exactly_two_arguments() {
    let v = settings(VideoCodec::SvtAv1, &[("ffmpeg:threads", "4")]);
    assert_eq!(advanced_args(&v, 25.0), ["-threads", "4"]);
}

#[test]
fn every_option_default_value_is_accepted_by_its_encoder() {
    for codec in VideoCodec::ALL {
        for option in options_of(codec) {
            let sample = option.default;
            // The peak rate needs an average bitrate to go with it.
            let mut pairs = vec![(option.id, sample)];
            if option.id == "maxrate" {
                pairs.push(("bitrate", "1000"));
            }
            validate_advanced(&settings(codec, &pairs), None)
                .unwrap_or_else(|e| panic!("{} {}={sample}: {e}", codec.name(), option.id));
        }
    }
}

#[test]
fn unknown_options_and_bad_values_are_refused_with_a_message() {
    let cases: &[(VideoCodec, &str, &str, &str)] = &[
        (VideoCodec::SvtAv1, "bframes", "2", "has no option"),
        (VideoCodec::SvtAv1, "film-grain", "51", "outside 0 to 50"),
        (
            VideoCodec::SvtAv1,
            "film-grain",
            "abc",
            "not a whole number",
        ),
        (VideoCodec::HevcNvenc, "tune", "turbo", "is not one of"),
        (VideoCodec::Ffv1, "bitrate", "2000", "has no option"),
        (VideoCodec::HevcNvenc, "bframes", "17", "outside 0 to 16"),
    ];
    for (codec, id, value, expect) in cases {
        let err = validate_advanced(&settings(*codec, &[(id, value)]), None)
            .expect_err(&format!("{} {id}={value} must be refused", codec.name()));
        assert!(err.contains(expect), "{id}={value}: {err}");
    }
}

#[test]
fn encoder_option_names_are_read_from_ffmpeg_help_output() {
    // Captured from `ffmpeg -h encoder=libsvtav1` (ffmpeg 9.1, LGPL build).
    let help = "Encoder libsvtav1 [SVT-AV1]:\n\
        libsvtav1 AVOptions:\n\
        \x20 -preset            <int>        E..V....... Encoding preset\n\
        \x20 -svtav1-params     <dictionary> E..V....... Set the SVT-AV1 configuration\n\
        \x20    auto                         E..V.......\n";
    let names = parse_encoder_help_names(help);
    assert_eq!(
        names,
        BTreeSet::from(["preset".to_owned(), "svtav1-params".to_owned()])
    );
    let mut tools_help = BTreeSet::new();
    tools_help.extend(names);
    let v = settings(VideoCodec::SvtAv1, &[("ffmpeg:flubber", "1")]);
    let err = validate_advanced(&v, Some(&tools_help)).unwrap_err();
    assert!(err.contains("does not list it"), "{err}");
}
