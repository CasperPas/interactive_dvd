//! State changes of the window: worker reports, start conditions, job
//! outcomes, presets; the script format; plain-language errors; and the
//! disc views on the first corpus disc (skipped unless `IDVD_CORPUS` is set).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use dvd_packer_gui::app_state::{AppState, DiscStatus, JobStatus, Tab, ToolsStatus};
use dvd_packer_gui::automation_script::{Step, parse_script};
use dvd_packer_gui::loaded_data::{LoadedDisc, ToolsInfo};
use dvd_packer_gui::settings_store::GuiSettings;
use dvd_packer_gui::structure_tree::SkipTarget;
use dvd_packer_gui::user_messages::pack_failure;
use dvd_packer_gui::worker::WorkerMessage;
use dvd_transcode::{FfmpegTools, PackSummary, Preset, ToolSource, TranscodeError, VideoCodec};

/// Tools that list software encoders only (no process is run for them).
fn software_tools() -> Box<ToolsInfo> {
    let tools = FfmpegTools {
        ffmpeg: "ffmpeg".into(),
        ffprobe: "ffprobe".into(),
        version: "7.1".into(),
        encoders: ["libsvtav1", "libx265", "flac", "aac"]
            .map(str::to_owned)
            .into(),
        source: ToolSource::System,
        probes: Default::default(),
        help_options: Default::default(),
    };
    let presets = Preset::ALL
        .into_iter()
        .map(|p| (p, p.settings(&tools)))
        .collect();
    Box::new(ToolsInfo {
        tools,
        codecs: vec![VideoCodec::SvtAv1, VideoCodec::X265],
        unavailable: Vec::new(),
        presets,
    })
}

#[test]
fn tools_report_fills_a_usable_preset_and_replaces_a_missing_encoder() {
    let mut remembered = GuiSettings::default();
    let mut gone = Preset::ArchivalAv1
        .settings(&software_tools().tools)
        .expect("svt")
        .0;
    gone.codec = VideoCodec::HevcNvenc;
    remembered.video = Some(gone);
    let mut s = AppState::new(remembered);
    assert!(matches!(s.tools, ToolsStatus::Probing));
    s.apply(
        WorkerMessage::ToolsProbed {
            request: 1,
            result: Ok(software_tools()),
        },
        Instant::now(),
    );
    // The hardware preset is not usable here, so the archival one is used.
    assert_eq!(s.settings.preset.as_deref(), Some("archival-av1"));
    assert_eq!(
        s.settings.video.as_ref().map(|v| v.codec),
        Some(VideoCodec::SvtAv1)
    );
    assert!(
        s.notice
            .as_deref()
            .is_some_and(|n| n.contains("hevc-nvenc"))
    );
    assert!(s.select_preset("balanced-upscale"));
    assert!(!s.select_preset("fast-hevc-hardware"));
    s.apply(
        WorkerMessage::ToolsProbed {
            request: 1,
            result: Err("no ffmpeg".into()),
        },
        Instant::now(),
    );
    assert!(matches!(&s.tools, ToolsStatus::Failed(e) if e == "no ffmpeg"));
}

#[test]
fn start_needs_a_disc_tools_and_output_and_outcomes_are_kept() {
    let mut s = AppState::new(GuiSettings::default());
    s.apply(
        WorkerMessage::ToolsProbed {
            request: 1,
            result: Ok(software_tools()),
        },
        Instant::now(),
    );
    assert!(s.job_to_start().unwrap_err().contains("Open a DVD"));
    s.begin_open(PathBuf::from("F:/A"));
    assert!(matches!(s.disc, DiscStatus::Loading));
    assert!(s.job_to_start().unwrap_err().contains("still being read"));
    // A report for a source that was replaced is ignored.
    s.begin_open(PathBuf::from("F:/B"));
    s.apply(
        WorkerMessage::DiscLoaded {
            path: PathBuf::from("F:/A"),
            result: Err("old".into()),
        },
        Instant::now(),
    );
    assert!(matches!(s.disc, DiscStatus::Loading));
    s.apply(
        WorkerMessage::DiscLoaded {
            path: PathBuf::from("F:/B"),
            result: Err("not a disc".into()),
        },
        Instant::now(),
    );
    assert!(matches!(&s.disc, DiscStatus::Failed(e) if e == "not a disc"));
    assert_eq!(s.job_to_start().unwrap_err(), "not a disc");

    let record = dvd_packer_gui::settings_mapping::JobRecord {
        source: "F:/B".into(),
        output: "D:/b.mkv".into(),
        work_dir: "D:/b.work".into(),
        ffmpeg: None,
        video: s.settings.video.clone().expect("video"),
        audio: s.settings.audio.clone(),
        structure: Default::default(),
        exclude_tracks: BTreeSet::new(),
        jobs: 1,
    };
    s.job_started(record.clone());
    assert!(s.is_running());
    assert_eq!(s.settings.interrupted.as_ref(), Some(&record));
    assert!(s.job_to_start().unwrap_err().contains("already running"));
    s.apply(
        WorkerMessage::PackFinished(Err(TranscodeError::Cancelled)),
        Instant::now(),
    );
    assert!(matches!(s.job, JobStatus::Cancelled));
    assert!(
        s.settings.interrupted.is_some(),
        "a cancelled pack stays resumable"
    );
    s.job_started(record);
    s.apply(
        WorkerMessage::PackFinished(Ok(PackSummary::default())),
        Instant::now(),
    );
    assert!(matches!(s.job, JobStatus::Finished(_)));
    assert!(s.settings.interrupted.is_none());
}

#[test]
fn scripts_parse_into_window_actions() {
    let steps = parse_script("# check\nopen F:/My Disc\nwait-ready\ntab audio  # tracks\nquality 22\nwait-encoding 0.5\nquit\n")
        .expect("parses");
    assert_eq!(
        steps,
        vec![
            Step::Open("F:/My Disc".into()),
            Step::WaitReady,
            Step::Tab(Tab::AudioSubtitles),
            Step::Quality(22),
            Step::WaitEncoding(0.5),
            Step::Quit,
        ]
    );
    assert!(parse_script("open").unwrap_err().contains("line 1"));
    assert!(
        parse_script("wait-ready\nfly")
            .unwrap_err()
            .contains("line 2")
    );
    assert!(parse_script("tab nope").is_err());
}

#[test]
fn errors_lead_with_plain_language() {
    let validation = pack_failure(&TranscodeError::Validation(vec!["x".into()]));
    assert!(validation.starts_with("The disc's navigation data failed the final check"));
    assert!(validation.contains("Details: manifest validation failed: x"));
    assert!(pack_failure(&TranscodeError::Cancelled).contains("Resume"));
    let tools = pack_failure(&TranscodeError::Tools("no libopus".into()));
    assert!(tools.contains("Video tab") && tools.contains("no libopus"));
    let foreign = pack_failure(&TranscodeError::WorkDirInUse {
        work: "D:/out/disc.work".into(),
    });
    assert!(foreign.contains("belongs to another disc") && foreign.contains("D:/out/disc.work"));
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
fn corpus_disc_views() {
    let Some(path) = first_disc() else {
        eprintln!("IDVD_CORPUS not set or empty; skipped");
        return;
    };
    let d = LoadedDisc::load(&path).expect("loads");
    assert_eq!(d.badge.titles, d.disc.vmg.titles.len());
    assert!(d.badge.runtime_ms > 0 && d.badge.menus > 0);
    let titles = &d.tree[0];
    assert_eq!(titles.rows.len(), d.disc.vmg.titles.len());
    assert_eq!(titles.rows[0].skip, Some(SkipTarget::Title(1)));
    // Every PGC row's key is one the structure options accept.
    let nav = dvd_core::manifest::build_navigation(&d.disc);
    for row in d.tree.iter().flat_map(|s| &s.rows) {
        if let Some(SkipTarget::Pgc(key)) = &row.skip {
            assert!(nav.pgcs.contains_key(key), "unknown key {key}");
        }
    }
    assert_eq!(d.first_play[0].1, None);
    assert!(d.first_play.len() > d.disc.vmg.titles.len());
    assert!(
        LoadedDisc::load(Path::new("C:/no/such/disc"))
            .unwrap_err()
            .contains("not a readable DVD-Video disc")
    );
}
