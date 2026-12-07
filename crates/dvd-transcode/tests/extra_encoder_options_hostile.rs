//! Extra ffmpeg options are hostile input: names and values that could move
//! keyframes, write or read files, set what InterDVD sets, or smuggle a
//! second option through a dictionary value are refused with a message.

use std::collections::BTreeMap;

use dvd_transcode::encoder_options::{advanced_args, validate_advanced};
use dvd_transcode::extra_encoder_options::parse_extra_lines;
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

/// Extra option `name=value` on `codec`, without the encoder's option list.
fn extra(codec: VideoCodec, name: &str, value: &str) -> Result<(), String> {
    let key = format!("ffmpeg:{name}");
    validate_advanced(&settings(codec, &[(key.as_str(), value)]), None)
}

#[test]
fn names_that_move_keyframes_are_refused() {
    let names = [
        "keyint",
        "min-keyint",
        "force_key_frames",
        "forced-idr",
        "idr_interval",
        "open-gop",
        "scenecut",
        "intra-refresh",
        "int_ref_type",
        "gop_size",
        "gops_per_idr",
    ];
    for name in names {
        for codec in [VideoCodec::X265, VideoCodec::HevcNvenc, VideoCodec::SvtAv1] {
            let err = extra(codec, name, "1").expect_err(name);
            assert!(
                err.contains("keyframes") || err.contains("open GOP"),
                "{name}: {err}"
            );
        }
    }
}

#[test]
fn names_that_read_or_write_files_are_refused() {
    let names = [
        "pass",
        "passlogfile",
        "stats",
        "stats_out",
        "stat-file",
        "qpfile",
        "csv",
        "dump",
        "recon",
        "analysis-load",
        "log_file",
        "output-file",
    ];
    for name in names {
        let err = extra(VideoCodec::X265, name, "1").expect_err(name);
        assert!(err.contains("refused"), "{name}: {err}");
    }
}

#[test]
fn names_that_set_codec_pixels_frames_or_inputs_are_refused() {
    let names = [
        "c",
        "codec",
        "pix_fmt",
        "pixel-format",
        "r",
        "s",
        "fps_mode",
        "vsync",
        "f",
        "i",
        "vf",
        "filter",
        "map",
    ];
    for name in names {
        assert!(
            extra(VideoCodec::SvtAv1, name, "1").is_err(),
            "{name} was accepted"
        );
    }
}

#[test]
fn malformed_names_and_values_are_refused() {
    let cases: &[(&str, &str, &str)] = &[
        ("b:v", "1000", "stream specifier"),
        ("-preset", "fast", "leading dash"),
        ("a b", "1", "not an option name"),
        ("x;rm", "1", "not an option name"),
        ("threads", "", "needs a value"),
        ("threads", "-1", "starts with a dash"),
        ("threads", "4\n-i", "control character"),
        ("threads", "4\0", "control character"),
        ("threads", &"9".repeat(600), "longer than"),
    ];
    for (name, value, expect) in cases {
        let err = extra(VideoCodec::SvtAv1, name, value).expect_err(name);
        assert!(err.contains(expect), "{name}={value:?}: {err}");
    }
}

#[test]
fn options_that_interdvd_sets_cannot_be_repeated() {
    let preset = extra(VideoCodec::SvtAv1, "preset", "8").unwrap_err();
    assert!(
        preset.contains("set by the encoder's own arguments"),
        "{preset}"
    );
    let tune = validate_advanced(
        &settings(
            VideoCodec::HevcNvenc,
            &[("tune", "ll"), ("ffmpeg:tune", "hq")],
        ),
        None,
    )
    .unwrap_err();
    assert!(tune.contains("tune is set by the Tuning option"), "{tune}");
    let maxrate = extra(VideoCodec::HevcNvenc, "maxrate", "9000").unwrap_err();
    assert!(maxrate.contains("Maximum rate"), "{maxrate}");
    let b = extra(VideoCodec::Av1Nvenc, "b", "9000").unwrap_err();
    assert!(b.contains("Average bitrate"), "{b}");
}

#[test]
fn dictionary_values_cannot_hide_a_second_option() {
    let cases: &[(&str, &str, &str)] = &[
        ("x265-params", "keyint=5", "keyint is refused"),
        ("x265-params", "min-keyint=5", "min-keyint is refused"),
        ("x265-params", "open-gop=1", "open-gop"),
        ("x265-params", "scenecut=0", "scenecut is refused"),
        ("x265-params", "intra-refresh=1", "intra-refresh is refused"),
        ("x265-params", "pass=2", "pass is refused"),
        ("x265-params", "stats=a", "stats is refused"),
        ("x265-params", "csv=a", "csv is refused"),
        ("x265-params", "qpfile=a", "qpfile is refused"),
        ("x265-params", "dump=1", "dump is refused"),
        ("x265-params", "recon-file=a", "recon-file is refused"),
        ("x264-params", "keyint=5", "keyint is refused"),
        ("svtav1-params", "keyint=-1", "keyint is refused"),
        (
            "svtav1-params",
            "irefresh-type=2",
            "irefresh-type is refused",
        ),
        ("svtav1-params", "stat-file=a", "stat-file is refused"),
        ("x265-params", "aq-mode=3:keyint=2", "keyint is refused"),
        ("x265-params", "aq-mode=3:aq-mode=2", "given twice"),
        ("x265-params", "aq-mode=\"3\"", "quotes"),
        ("x265-params", "aq-mode=3\\:keyint=5", "quotes"),
        ("x265-params", "aq-mode", "not key=value"),
        ("x265-params", "aq-mode==3", "not allowed"),
        ("x265-params", "a:b", "not key=value"),
        ("x265-params", "aq-mode=3;rm", "not allowed"),
        (
            "x265-params",
            "log-level=none",
            "set by the encoder's own arguments",
        ),
    ];
    for (name, value, expect) in cases {
        let codec = if *name == "x264-params" {
            VideoCodec::X264
        } else if *name == "svtav1-params" {
            VideoCodec::SvtAv1
        } else {
            VideoCodec::X265
        };
        let err = extra(codec, name, value).expect_err(&format!("{name}={value}"));
        assert!(err.contains(expect), "{name}={value}: {err}");
    }
}

#[test]
fn dictionary_keys_already_set_by_a_managed_option_are_refused() {
    let err = validate_advanced(
        &settings(
            VideoCodec::SvtAv1,
            &[
                ("film-grain", "20"),
                ("ffmpeg:svtav1-params", "film-grain=30"),
            ],
        ),
        None,
    )
    .unwrap_err();
    assert!(
        err.contains("film-grain is set by the Film grain option"),
        "{err}"
    );
}

#[test]
fn safe_extra_options_are_accepted_and_written_once() {
    assert!(extra(VideoCodec::SvtAv1, "threads", "4").is_ok());
    assert!(extra(VideoCodec::SvtAv1, "bf", "2").is_ok());
    assert!(
        extra(
            VideoCodec::X265,
            "x265-params",
            "rc-lookahead=20:psy-rd=2.0,1.0"
        )
        .is_ok()
    );
    let v = settings(
        VideoCodec::SvtAv1,
        &[("ffmpeg:svtav1-params", "tile-rows=1")],
    );
    assert_eq!(advanced_args(&v, 25.0), ["-svtav1-params", "tile-rows=1"]);
}

#[test]
fn extra_lines_keep_good_entries_and_report_bad_ones() {
    let text = "threads=4\n\n-preset=6\nkeyint=5\nthreads=2\nno-equals\nbf=2\n";
    let (entries, problems) = parse_extra_lines(VideoCodec::SvtAv1, text);
    assert_eq!(
        entries,
        [
            ("ffmpeg:threads".to_owned(), "4".to_owned()),
            ("ffmpeg:bf".to_owned(), "2".to_owned()),
        ]
    );
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert!(problems[0].starts_with("line 3: write the name without the leading dash"));
    assert!(problems[1].starts_with("line 4: keyint is refused"));
    assert!(problems[2].starts_with("line 5: threads is given twice"));
    assert!(problems[3].starts_with("line 6: write name=value"));
}

#[test]
fn dictionary_keys_that_read_files_are_refused() {
    use dvd_transcode::extra_encoder_options::check_extra_option;
    for (codec, option, value) in [
        (VideoCodec::X265, "x265-params", "zonefile=zones.txt"),
        (VideoCodec::X265, "x265-params", "scaling-list=list.txt"),
        (VideoCodec::X265, "x265-params", "dhdr10-info=meta.json"),
        (VideoCodec::X264, "x264-params", "cqmfile=matrix.cfg"),
        (VideoCodec::SvtAv1, "svtav1-params", "fgs-table=grain.tbl"),
        (VideoCodec::X265, "x265-params", "aq-mode=/etc/passwd"),
    ] {
        assert!(
            check_extra_option(codec, option, value, None).is_err(),
            "{option}={value}"
        );
    }
}
