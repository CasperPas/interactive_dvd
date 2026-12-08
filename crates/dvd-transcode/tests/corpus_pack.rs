//! Corpus pack, skipped unless `IDVD_CORPUS` names a directory of discs.
//!
//! For the first disc: pack title 1 only (every other title skipped, so
//! the feature is not encoded), cancelling the first run after one segment
//! has finished; the rerun must resume that segment instead of encoding it
//! again, and the packed file must pass the job's own read-back checks.
//! Then the manifest is rebuilt from the attachments dumped out of the
//! file. Work and output go to `IDVD_PACK_SCRATCH` (default: the system
//! temp directory) and stay there between runs, so extraction resumes;
//! never into the repository.

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

use dvd_core::manifest::{StructureOptions, build_navigation};
use dvd_transcode::pack_record::manifest_json;
use dvd_transcode::source_fingerprint::SOURCE_FINGERPRINT_FILE;
use dvd_transcode::{
    AudioSettings, CancelToken, EventSender, FfmpegTools, PackEvent, PackJob, PackOptions, Preset,
    TranscodeError, rebuild_manifest,
};

fn first_disc(root: &Path) -> Option<PathBuf> {
    let mut discs: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.join("VIDEO_TS").is_dir())
        .collect();
    discs.sort();
    discs.into_iter().next()
}

/// Runs the job; cancels it once `cancel_after` segments have finished.
fn run(
    job: &PackJob,
    cancel_after: Option<usize>,
) -> dvd_transcode::Result<dvd_transcode::PackSummary> {
    let (tx, rx) = channel();
    let cancel = CancelToken::new();
    let watcher = {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            let mut finished = 0;
            for event in rx {
                if let PackEvent::SegmentFinished { .. } = event {
                    finished += 1;
                    if cancel_after.is_some_and(|n| finished >= n) {
                        cancel.cancel();
                    }
                }
            }
            finished
        })
    };
    let result = job.run(&EventSender::new(tx), &cancel);
    let _ = watcher.join();
    result
}

#[test]
fn corpus_pack_resumes_after_cancel_and_rebuilds() {
    let Some(root) = std::env::var_os("IDVD_CORPUS") else {
        eprintln!("IDVD_CORPUS not set; skipped");
        return;
    };
    let Some(disc) = first_disc(Path::new(&root)) else {
        eprintln!("no disc folder in IDVD_CORPUS; skipped");
        return;
    };
    let tools = FfmpegTools::locate(None).expect("ffmpeg on PATH");
    let (mut video, _) = Preset::FastHevcHardware
        .settings(&tools)
        .or_else(|| Preset::ArchivalAv1.settings(&tools))
        .expect("a usable preset");
    if !video.codec.is_hardware() {
        video.preset = "12".into();
    }
    let source = dvd_parser::open(&disc).expect("disc opens");
    let titles = build_navigation(&dvd_parser::parse_disc(source.as_ref()).expect("parses")).titles;
    let base = std::env::var_os("IDVD_PACK_SCRATCH").map_or_else(
        || std::env::temp_dir().join("idvd-corpus-pack"),
        PathBuf::from,
    );
    let options = PackOptions {
        source: disc.clone(),
        output: base.join("title1.mkv"),
        work_dir: base.join("work"),
        keep_work_dir: true,
        ffmpeg: None,
        video,
        audio: AudioSettings::default(),
        structure: StructureOptions {
            skip_titles: titles.iter().map(|t| t.ttn).filter(|&n| n != 1).collect(),
            ..StructureOptions::default()
        },
        exclude_tracks: Default::default(),
        jobs: 1,
    };
    // A work folder from before work folders recorded their disc is refused
    // by the job; start that one afresh.
    if !base.join("work").join(SOURCE_FINGERPRINT_FILE).is_file() {
        let _ = std::fs::remove_dir_all(base.join("work"));
    }
    let _ = std::fs::remove_dir_all(base.join("work").join("enc"));
    let job = PackJob::new(options.clone());
    match run(&job, Some(1)) {
        Err(TranscodeError::Cancelled) => {}
        other => panic!("expected a cancelled run, got {other:?}"),
    }
    let summary = run(&job, None).expect("rerun packs");
    assert!(summary.segments_resumed >= 1, "{summary:?}");
    assert!(summary.size_bytes > 0 && summary.chapters >= 1);

    let dump = base.join("dump");
    std::fs::create_dir_all(&dump).expect("dump dir");
    let status = dvd_transcode::tool_command::tool_command(&tools.ffmpeg)
        .current_dir(&dump)
        .args(["-v", "error", "-y", "-dump_attachment:t", "", "-i"])
        .arg(&summary.output)
        .args(["-t", "0", "-f", "null", "-"])
        .status()
        .expect("ffmpeg runs");
    assert!(status.success());
    let read = |f: &str| std::fs::read(dump.join(f)).expect("attachment dumped");
    let rebuilt = rebuild_manifest(&read("ifo.zip"), &read("sector-map.json")).expect("rebuilds");
    assert_eq!(
        manifest_json(&rebuilt).expect("serializes"),
        read("manifest.json")
    );
}
