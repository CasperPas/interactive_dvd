//! Reads the muxed file back before it is published: global tag,
//! chapters, attachments (names, MIME types, bytes), the manifest rebuilt
//! from the attached `ifo.zip` + `sector-map.json`, track numbers, a
//! keyframe at every cell start, and the audio offset at every piece start.

use std::path::Path;

use dvd_core::manifest::{FORMAT_VERSION, Manifest};

use crate::error::{Result, TranscodeError, io_err};
use crate::ffmpeg_command::strings;
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_capture;
use crate::job_events::CancelToken;
use crate::matroska_mux::{MuxPlan, TrackKind};
use crate::pack_record::{manifest_json, rebuild_manifest};
use crate::timestamp_probe::{keyframes, probe_json, probe_packets};
use crate::track_readback::read_track_numbers;

/// Largest accepted audio offset error at a piece start, seconds.
const MAX_JOIN_DRIFT: f64 = 0.040;

/// What verification needs.
#[derive(Debug, Clone, Copy)]
pub struct VerifyInputs<'a> {
    pub tools: &'a FfmpegTools,
    pub work: &'a Path,
    /// The muxed file (absolute path).
    pub file: &'a Path,
    pub manifest: &'a Manifest,
    pub plan: &'a MuxPlan,
    pub chapters: usize,
    /// Per audio track tag: (segment offset, disc audio start relative to
    /// the segment's first video frame).
    pub joins: &'a [(String, Vec<(f64, f64)>)],
    /// Stops the ffprobe and ffmpeg runs of the checks when the pack is cancelled.
    pub cancel: &'a CancelToken,
}

/// Runs every check; returns report lines and the largest join drift in
/// milliseconds, or the list of failed checks.
pub fn verify_output(i: &VerifyInputs<'_>) -> Result<(Vec<String>, f64)> {
    let name = i.file.display().to_string();
    let mut lines = Vec::new();
    let mut failed = Vec::new();
    let mut check = |ok: bool, text: String| {
        if ok {
            lines.push(format!("ok: {text}"))
        } else {
            failed.push(text)
        }
    };
    let info = probe_json(i.tools, i.work, &name, i.cancel)?;
    let tag = info["format"]["tags"]["DVD_INTERACTIVE_FORMAT"].as_str();
    check(
        tag == Some(FORMAT_VERSION),
        format!("tag DVD_INTERACTIVE_FORMAT = {tag:?}"),
    );
    let chapters = info["chapters"].as_array().map_or(0, Vec::len);
    check(
        chapters == i.chapters,
        format!("{chapters} chapters (expected {})", i.chapters),
    );
    let streams = info["streams"].as_array().cloned().unwrap_or_default();
    let attached: Vec<(String, String)> = streams
        .iter()
        .filter(|s| s["codec_type"].as_str() == Some("attachment"))
        .map(|s| {
            let t = |k: &str| s["tags"][k].as_str().unwrap_or_default().to_owned();
            (t("filename"), t("mimetype"))
        })
        .collect();
    let expected: Vec<(String, String)> = i
        .plan
        .attachments
        .iter()
        .map(|a| (a.filename.clone(), a.mimetype.clone()))
        .collect();
    check(attached == expected, format!("attachments {attached:?}"));

    let dump_dir = i.work.join("verify");
    std::fs::create_dir_all(&dump_dir).map_err(io_err(&dump_dir))?;
    let mut args = strings(&["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    for (n, a) in i.plan.attachments.iter().enumerate() {
        args.extend([
            format!("-dump_attachment:t:{n}"),
            format!("verify/{}", a.filename),
        ]);
    }
    args.extend(["-i".to_owned(), name.clone()]);
    args.extend(strings(&["-t", "0", "-f", "null", "-"]));
    run_capture(&i.tools.ffmpeg, &args, i.work, i.cancel)?;
    for a in &i.plan.attachments {
        let dumped = std::fs::read(dump_dir.join(&a.filename)).unwrap_or_default();
        let source = std::fs::read(i.work.join(&a.path)).map_err(io_err(&i.work.join(&a.path)))?;
        check(
            dumped == source,
            format!(
                "attachment {} extracts byte-identical ({} bytes)",
                a.filename,
                dumped.len()
            ),
        );
    }
    let read = |f: &str| std::fs::read(dump_dir.join(f)).map_err(io_err(&dump_dir.join(f)));
    let rebuilt = manifest_json(&rebuild_manifest(
        &read("ifo.zip")?,
        &read("sector-map.json")?,
    )?)?;
    // Kept beside the dumped attachments for inspection when they differ.
    let rebuilt_path = dump_dir.join("manifest.rebuilt.json");
    std::fs::write(&rebuilt_path, &rebuilt).map_err(io_err(&rebuilt_path))?;
    check(
        rebuilt == read("manifest.json")?,
        "manifest rebuilt from ifo.zip + sector-map.json is identical".into(),
    );

    let numbers = read_track_numbers(i.tools, i.work, i.file, i.cancel)?;
    let video_ok = i
        .manifest
        .video
        .as_ref()
        .is_some_and(|v| v.track == numbers.video);
    let tracks_ok = i.plan.tracks.iter().all(|t| {
        let in_manifest = i.manifest.tracks.get(&t.domain).and_then(|d| match t.kind {
            TrackKind::Audio => d.audio.get(&t.stream),
            TrackKind::Subtitle => d.subpicture.get(&t.stream),
        });
        in_manifest.is_some() && in_manifest == numbers.tagged.get(&t.tag())
    });
    check(
        video_ok && tracks_ok,
        format!(
            "track numbers read back match the manifest ({} tracks)",
            numbers.all.len()
        ),
    );

    let keys = keyframes(&probe_packets(i.tools, i.work, &name, "v:0", i.cancel)?);
    let missing: Vec<&String> = i
        .manifest
        .timeline
        .iter()
        .filter(|(_, r)| !keys.iter().any(|k| (k - r.start).abs() < 0.0005))
        .map(|(k, _)| k)
        .collect();
    check(
        missing.is_empty(),
        format!(
            "every cell start ({}) is a video keyframe; missing {missing:?}",
            i.manifest.timeline.len()
        ),
    );

    let mut max_drift: f64 = 0.0;
    for (n, (tag, joins)) in i.joins.iter().enumerate() {
        let packets = probe_packets(i.tools, i.work, &name, &format!("a:{n}"), i.cancel)?;
        for &(offset, disc_rel) in joins {
            let Some(first) = packets
                .iter()
                .map(|p| p.pts)
                .filter(|&t| t >= offset - 0.1)
                .reduce(f64::min)
            else {
                check(false, format!("{tag}: no audio after {offset:.3}"));
                continue;
            };
            let drift = ((first - offset) - disc_rel).abs();
            max_drift = max_drift.max(drift);
            check(
                drift <= MAX_JOIN_DRIFT,
                format!(
                    "{tag} at {offset:.3} s: audio starts {:+.1} ms from the video (disc {:+.1} ms)",
                    (first - offset) * 1000.0,
                    disc_rel * 1000.0
                ),
            );
        }
    }
    if failed.is_empty() {
        Ok((lines, max_drift * 1000.0))
    } else {
        Err(TranscodeError::Verification(failed))
    }
}
