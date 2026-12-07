//! Cancelling encoder detection and settings tests: the run ends with
//! `Cancelled` and no verdict. The mid-run case needs a real ffmpeg and runs
//! only when `IDVD_FFMPEG` names one (a folder or the binary).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dvd_transcode::encoder_probe::{
    PROBE_TIMEOUT, SETTINGS_PROBE_TIMEOUT, probe_codecs, probe_settings,
};
use dvd_transcode::{
    CancelToken, Deinterlace, FfmpegTools, ToolSource, TranscodeError, VideoCodec, VideoSettings,
};

/// Tools for a program that does not exist: any run of it would fail, so a
/// result of `Cancelled` shows the cancel was seen before anything started.
fn missing_tools() -> FfmpegTools {
    FfmpegTools {
        ffmpeg: PathBuf::from("no-such-ffmpeg-for-tests"),
        ffprobe: PathBuf::from("no-such-ffprobe-for-tests"),
        version: "9.1".into(),
        encoders: BTreeSet::from(["libsvtav1".to_owned(), "libx265".to_owned()]),
        source: ToolSource::Chosen,
        probes: Default::default(),
        help_options: Default::default(),
    }
}

fn svt_settings(preset: &str) -> VideoSettings {
    VideoSettings {
        codec: VideoCodec::SvtAv1,
        quality: 24,
        preset: preset.to_owned(),
        ten_bit: true,
        deinterlace: Deinterlace::Off,
        upscale: false,
        advanced: Default::default(),
    }
}

#[test]
fn a_cancelled_detection_returns_cancelled_without_a_verdict() {
    let cancel = CancelToken::new();
    cancel.cancel();
    let err = probe_codecs(
        &missing_tools(),
        &[VideoCodec::SvtAv1, VideoCodec::X265],
        &cancel,
    )
    .expect_err("a cancelled detection gives no results");
    assert!(matches!(err, TranscodeError::Cancelled), "{err}");
}

#[test]
fn a_cancelled_settings_test_returns_cancelled() {
    let cancel = CancelToken::new();
    cancel.cancel();
    let err = probe_settings(&missing_tools(), &svt_settings("6"), &cancel)
        .expect_err("a cancelled test gives no verdict");
    assert!(matches!(err, TranscodeError::Cancelled), "{err}");
}

#[test]
fn a_detection_cancelled_while_ffmpeg_runs_stops_early() {
    let Some(path) = std::env::var_os("IDVD_FFMPEG") else {
        eprintln!("IDVD_FFMPEG is not set; skipped");
        return;
    };
    let tools = FfmpegTools::locate(Some(Path::new(&path))).expect("ffmpeg locates");
    // Preset 0 is slow enough that the cancel lands while the encode runs.
    let settings = svt_settings("0");
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    let started = Instant::now();
    let worker = std::thread::spawn(move || probe_settings(&tools, &settings, &cancel));
    std::thread::sleep(Duration::from_millis(300));
    trigger.cancel();
    let result = worker.join().expect("the probe thread ends");
    assert!(
        matches!(result, Err(TranscodeError::Cancelled)),
        "expected Cancelled, got {result:?}"
    );
    assert!(
        started.elapsed() < SETTINGS_PROBE_TIMEOUT,
        "the cancel did not stop the run in time"
    );
}

#[test]
fn detection_and_settings_test_time_limits_are_pinned() {
    assert_eq!(PROBE_TIMEOUT, Duration::from_secs(10));
    assert_eq!(SETTINGS_PROBE_TIMEOUT, Duration::from_secs(60));
}
