//! Window choices that change with the ffmpeg in use: resuming a pack from
//! a settings file written before the included ffmpeg, the 10-bit choice
//! an encoder cannot make, the Extra options text, and the results of an
//! earlier ffmpeg check or settings test.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use dvd_packer_gui::advanced_choices::TestState;
use dvd_packer_gui::app_state::AppState;
use dvd_packer_gui::loaded_data::ToolsInfo;
use dvd_packer_gui::settings_mapping::{missing_encoder_message, resume_ffmpeg};
use dvd_packer_gui::settings_store::{GuiSettings, load};
use dvd_packer_gui::worker::WorkerMessage;
use dvd_transcode::{
    EncoderProbe, FfmpegTools, Preset, ToolSource, Verdict, VideoCodec, VideoSettings,
};

/// The tools of an ffmpeg that lists `codecs`' encoders; `probes` gives the
/// probe results (none means unprobed).
fn tools_with(codecs: &[VideoCodec], probes: Vec<(VideoCodec, EncoderProbe)>) -> Box<ToolsInfo> {
    let tools = FfmpegTools {
        ffmpeg: "ffmpeg".into(),
        ffprobe: "ffprobe".into(),
        version: "9.1".into(),
        encoders: codecs.iter().map(|c| c.encoder().to_owned()).collect(),
        source: ToolSource::Chosen,
        probes: probes.into_iter().collect::<BTreeMap<_, _>>(),
        help_options: Default::default(),
    };
    let presets = Preset::ALL
        .into_iter()
        .map(|p| (p, p.settings(&tools)))
        .collect();
    Box::new(ToolsInfo {
        tools,
        codecs: codecs.to_vec(),
        unavailable: Vec::new(),
        presets,
    })
}

fn usable(ten_bit: Verdict) -> EncoderProbe {
    EncoderProbe {
        eight_bit: Verdict::Usable,
        ten_bit,
    }
}

fn settings_with_video(video: VideoSettings) -> GuiSettings {
    GuiSettings {
        video: Some(video),
        ..GuiSettings::default()
    }
}

fn svt_settings() -> VideoSettings {
    Preset::ArchivalAv1
        .settings(&tools_with(&[VideoCodec::SvtAv1], Vec::new()).tools)
        .expect("svt-av1 is listed")
        .0
}

/// A settings file as version 0.1.0 wrote it: no `advanced` option of the
/// video, no `ffmpeg` in the records that were saved with the default ffmpeg.
const SETTINGS_0_1_0: &str = r#"{
  "ffmpeg": null,
  "preset": "balanced-upscale",
  "video": {
    "codec": "x265",
    "quality": 24,
    "preset": "medium",
    "ten_bit": true,
    "deinterlace": "bwdif",
    "upscale": true
  },
  "audio": { "compressed": "copy", "lpcm": "flac", "bitrate_kbps": 192 },
  "output_dir": null,
  "jobs": 2,
  "last_source": "C:/discs/NEF/VIDEO_TS",
  "interrupted": {
    "source": "C:/discs/NEF/VIDEO_TS",
    "output": "C:/out/nef.mkv",
    "work_dir": "C:/out/nef.work",
    "ffmpeg": null,
    "video": {
      "codec": "x265",
      "quality": 24,
      "preset": "medium",
      "ten_bit": true,
      "deinterlace": "bwdif",
      "upscale": true
    },
    "audio": { "compressed": "copy", "lpcm": "flac", "bitrate_kbps": 192 },
    "structure": { "skip_titles": [2], "skip_pgcs": [], "first_play": null },
    "exclude_tracks": ["vts1t/subpicture/0"],
    "jobs": 2
  }
}"#;

#[test]
fn a_0_1_0_settings_file_loads_with_its_unfinished_x265_pack() {
    let path: PathBuf =
        std::env::temp_dir().join(format!("idvd-settings-0-1-0-{}.json", std::process::id()));
    std::fs::write(&path, SETTINGS_0_1_0).expect("fixture written");
    let loaded = load(&path);
    std::fs::remove_file(&path).ok();

    assert_eq!(loaded.preset.as_deref(), Some("balanced-upscale"));
    assert_eq!(loaded.jobs, 2);
    let video = loaded.video.clone().expect("video kept");
    assert_eq!(video.codec, VideoCodec::X265);
    assert!(
        video.advanced.is_empty(),
        "a 0.1.0 video has no advanced options"
    );
    let job = loaded
        .interrupted
        .clone()
        .expect("the unfinished pack is kept");
    assert_eq!(job.ffmpeg, None, "0.1.0 records name no ffmpeg");
    assert_eq!(job.video.codec, VideoCodec::X265);
    assert_eq!(job.structure.skip_titles, [2]);
    assert!(job.exclude_tracks.contains("vts1t/subpicture/0"));
    assert_eq!(loaded.audio.track_codecs.len(), 0);
}

#[test]
fn a_record_without_an_ffmpeg_takes_the_chosen_one_and_keeps_its_own() {
    let chosen = Path::new("C:/tools/ffmpeg/bin/ffmpeg.exe");
    let own = PathBuf::from("D:/gpl/ffmpeg.exe");
    assert_eq!(
        resume_ffmpeg(None, Some(chosen)),
        Some(chosen.to_path_buf())
    );
    assert_eq!(resume_ffmpeg(Some(own.clone()), Some(chosen)), Some(own));
    assert_eq!(resume_ffmpeg(None, None), None);
}

#[test]
fn the_missing_encoder_message_says_what_to_do() {
    let included = missing_encoder_message(VideoCodec::X265, None);
    assert!(included.contains("x265"), "{included}");
    assert!(
        included.contains("Choose an ffmpeg that has x265"),
        "{included}"
    );
    assert!(included.ends_with("then press Resume again."), "{included}");
    let named = missing_encoder_message(VideoCodec::X265, Some(Path::new("C:/a/ffmpeg.exe")));
    assert!(named.contains("C:/a/ffmpeg.exe"), "{named}");
}

#[test]
fn a_ten_bit_choice_the_encoder_cannot_make_is_cleared_on_detection() {
    let refused = EncoderProbe {
        eight_bit: Verdict::Usable,
        ten_bit: Verdict::Refused("no 10-bit output here".into()),
    };
    let mut video = svt_settings();
    video.ten_bit = true;
    let mut s = AppState::new(settings_with_video(video));
    let info = tools_with(&[VideoCodec::SvtAv1], vec![(VideoCodec::SvtAv1, refused)]);
    s.apply(
        WorkerMessage::ToolsProbed {
            request: 1,
            result: Ok(info),
        },
        Instant::now(),
    );
    let video = s.settings.video.as_ref().expect("video kept");
    assert_eq!(video.codec, VideoCodec::SvtAv1);
    assert!(!video.ten_bit);
}

#[test]
fn a_ten_bit_choice_the_encoder_can_make_is_kept_on_detection() {
    let mut video = svt_settings();
    video.ten_bit = true;
    let mut s = AppState::new(settings_with_video(video));
    let info = tools_with(
        &[VideoCodec::SvtAv1],
        vec![(VideoCodec::SvtAv1, usable(Verdict::Usable))],
    );
    s.apply(
        WorkerMessage::ToolsProbed {
            request: 1,
            result: Ok(info),
        },
        Instant::now(),
    );
    assert!(s.settings.video.as_ref().is_some_and(|v| v.ten_bit));
}

#[test]
fn a_preset_or_a_detected_replacement_brings_its_extra_options_text() {
    let mut video = svt_settings();
    video
        .advanced
        .insert("ffmpeg:threads".to_owned(), "4".to_owned());
    let s = AppState::new(settings_with_video(video));
    assert_eq!(s.advanced_extra, "threads=4");

    // The encoder of the saved settings is gone: detection puts in a preset.
    let mut gone = svt_settings();
    gone.codec = VideoCodec::HevcNvenc;
    gone.advanced = BTreeMap::from([("ffmpeg:threads".to_owned(), "4".to_owned())]);
    let mut s = AppState::new(settings_with_video(gone));
    s.apply(
        WorkerMessage::ToolsProbed {
            request: 1,
            result: Ok(tools_with(&[VideoCodec::SvtAv1], Vec::new())),
        },
        Instant::now(),
    );
    assert_eq!(
        s.settings.video.as_ref().map(|v| v.codec),
        Some(VideoCodec::SvtAv1)
    );
    assert_eq!(
        s.advanced_extra, "",
        "the box shows the preset's options, none"
    );

    // A preset chosen from the summary replaces the text too.
    let mut s = AppState::new(GuiSettings::default());
    s.apply(
        WorkerMessage::ToolsProbed {
            request: 1,
            result: Ok(tools_with(&[VideoCodec::SvtAv1], Vec::new())),
        },
        Instant::now(),
    );
    s.advanced_extra = "threads=4".to_owned();
    assert!(s.select_preset("archival-av1"));
    assert_eq!(s.advanced_extra, "");
}

#[test]
fn choosing_another_ffmpeg_drops_the_earlier_check_and_settings_test() {
    let mut s = AppState::new(GuiSettings::default());
    s.settings_test = TestState::Done {
        settings: svt_settings(),
        outcome: Ok(()),
    };
    let request = s.ffmpeg_changed(Some(PathBuf::from("C:/other/ffmpeg.exe")));
    assert_eq!(request, s.tools_request);
    assert_eq!(s.settings_test, TestState::NotTested);
    assert!(matches!(
        s.tools,
        dvd_packer_gui::app_state::ToolsStatus::Probing
    ));
    assert_eq!(
        s.settings.ffmpeg.as_deref(),
        Some(Path::new("C:/other/ffmpeg.exe"))
    );
}
