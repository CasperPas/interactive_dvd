//! Progress maths, the settings file and the mapping from window choices
//! to pack options.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dvd_core::manifest::StructureOptions;
use dvd_packer_gui::progress_model::{FooterStage, PackProgress, format_duration};
use dvd_packer_gui::settings_mapping::{JobChoices, default_output, job_record, work_dir_for};
use dvd_packer_gui::settings_store::{GuiSettings, load, save};
use dvd_transcode::{
    AudioCodec, AudioSettings, Deinterlace, PackEvent, PackOptions, PackStage, VideoCodec,
    VideoSettings,
};

fn video() -> VideoSettings {
    VideoSettings {
        codec: VideoCodec::HevcNvenc,
        quality: 24,
        preset: "p5".into(),
        ten_bit: false,
        deinterlace: Deinterlace::Bwdif,
        upscale: false,
        advanced: Default::default(),
    }
}

#[test]
fn four_stage_progress_eta_and_fps() {
    let t0 = Instant::now();
    let at = |s: u64| t0 + Duration::from_secs(s);
    let mut p = PackProgress::default();
    p.apply(&PackEvent::Stage(PackStage::Parsing), at(0));
    assert_eq!(p.stage(), Some(FooterStage::Parsing));
    p.apply(&PackEvent::Stage(PackStage::Extracting), at(1));
    let extract = |domain: &str, done, total| PackEvent::Extract {
        domain: domain.into(),
        sectors_done: done,
        sectors_total: total,
        resumed: false,
    };
    p.apply(&extract("vmgm", 50, 100), at(2));
    p.apply(&extract("vts1t", 0, 300), at(2));
    assert!((p.fraction(FooterStage::Extracting) - 0.125).abs() < 1e-9);
    assert_eq!(p.fraction(FooterStage::Parsing), 1.0);
    assert_eq!(p.fraction(FooterStage::Encoding), 0.0);

    p.apply(&PackEvent::Stage(PackStage::Encoding), at(10));
    p.apply(
        &PackEvent::EncodePlan {
            segments: vec![("a".into(), 100.0), ("b".into(), 300.0)],
        },
        at(10),
    );
    // A segment from an earlier run counts as done but not as speed.
    p.apply(
        &PackEvent::SegmentResumed {
            segment: "a".into(),
        },
        at(10),
    );
    assert!((p.fraction(FooterStage::Encoding) - 0.25).abs() < 1e-9);
    let encode = |done, fps| PackEvent::Encode {
        segment: "b".into(),
        done_seconds: done,
        total_seconds: 300.0,
        fps,
        speed: None,
    };
    p.apply(&encode(0.0, Some(400.0)), at(10));
    p.apply(&encode(100.0, Some(420.0)), at(20));
    assert_eq!(p.fps(), Some(420.0));
    // 100 of the remaining 300 s in 10 s: 200 s left take 20 s.
    let eta = p.eta(at(20)).expect("eta");
    assert!((eta.as_secs_f64() - 20.0).abs() < 1e-6, "{eta:?}");
    p.apply(
        &PackEvent::SegmentFinished {
            segment: "b".into(),
            elapsed_seconds: 30.0,
        },
        at(40),
    );
    assert_eq!(p.fraction(FooterStage::Encoding), 1.0);
    assert_eq!(p.fps(), None);

    p.apply(&PackEvent::Stage(PackStage::Measuring), at(41));
    p.apply(&PackEvent::Stage(PackStage::Muxing), at(42));
    assert_eq!(p.stage(), Some(FooterStage::Packing));
    p.apply(
        &PackEvent::Mux {
            done_seconds: 30.0,
            total_seconds: 120.0,
        },
        at(43),
    );
    assert!((p.fraction(FooterStage::Packing) - 0.25).abs() < 1e-9);
    p.apply(&PackEvent::Stage(PackStage::Verifying), at(50));
    assert_eq!(p.fraction(FooterStage::Packing), 1.0);
    assert_eq!(format_duration(Duration::from_secs(3723)), "1:02:03");
    assert_eq!(format_duration(Duration::from_secs(83)), "1:23");
}

#[test]
fn settings_file_round_trip() {
    let dir = std::env::temp_dir().join(format!("idvd-gui-settings-{}", std::process::id()));
    let path = dir.join("nested").join("packer-gui.json");
    assert_eq!(
        load(&path),
        GuiSettings::default(),
        "missing file gives defaults"
    );
    let mut s = GuiSettings {
        ffmpeg: Some(PathBuf::from("C:/tools/ffmpeg.exe")),
        preset: None,
        video: Some(video()),
        jobs: 3,
        output_dir: Some(PathBuf::from("D:/videos")),
        ..GuiSettings::default()
    };
    s.audio.compressed = AudioCodec::Opus;
    save(&path, &s).expect("saves");
    assert_eq!(load(&path), s);
    std::fs::write(&path, b"{ not json").expect("overwrite");
    assert_eq!(
        load(&path),
        GuiSettings::default(),
        "corrupt file gives defaults"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn window_choices_become_the_pack_options_the_cli_builds() {
    let structure = StructureOptions {
        skip_titles: vec![3],
        ..StructureOptions::default()
    };
    let exclude: BTreeSet<String> = ["vts1t/subpicture/0".to_owned()].into();
    let mut audio = AudioSettings::default();
    audio
        .track_codecs
        .insert("vts1t/audio/0".into(), AudioCodec::Aac);
    let v = video();
    let mut choices = JobChoices {
        source: None,
        output: Some(Path::new("D:/out/disc.mkv")),
        ffmpeg: None,
        video: Some(&v),
        audio: &audio,
        structure: &structure,
        exclude_tracks: &exclude,
        jobs: 0,
    };
    assert!(job_record(&choices).unwrap_err().contains("Open a DVD"));
    choices.source = Some(Path::new("F:/DISC/VIDEO_TS"));
    choices.output = Some(Path::new("D:/out/disc.mp4"));
    assert!(job_record(&choices).unwrap_err().contains(".mkv"));
    choices.output = Some(Path::new("D:/out/disc.mkv"));
    let record = job_record(&choices).expect("complete");
    let options: PackOptions = (&record).into();
    assert_eq!(
        options,
        PackOptions {
            source: "F:/DISC/VIDEO_TS".into(),
            output: "D:/out/disc.mkv".into(),
            work_dir: "D:/out/disc.work".into(),
            keep_work_dir: false,
            ffmpeg: None,
            video: v.clone(),
            audio: audio.clone(),
            structure: structure.clone(),
            exclude_tracks: exclude.clone(),
            jobs: 1,
        }
    );
    let json = serde_json::to_string(&record).expect("serializes");
    assert_eq!(
        serde_json::from_str::<dvd_packer_gui::settings_mapping::JobRecord>(&json).ok(),
        Some(record)
    );
    assert_eq!(
        work_dir_for(Path::new("x/a.b.mkv")),
        Path::new("x/a.b.work")
    );
    assert_eq!(
        default_output(Path::new("out"), "NEF: Adv/DVD?"),
        Path::new("out").join("NEF_ Adv_DVD_.mkv")
    );
    assert_eq!(
        default_output(Path::new("out"), " .. "),
        Path::new("out").join("dvd.mkv")
    );
}
