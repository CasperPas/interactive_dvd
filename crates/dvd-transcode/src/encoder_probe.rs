//! Encoder probe: a one-second test encode with an encoder, run with the
//! same arguments a pack uses (`video_codec_args`, the device and upload
//! filter, a forced keyframe mid-way), then checked with ffprobe.
//!
//! An encoder is usable at a bit depth when the encode finishes in time, has
//! its frames, and keeps the forced keyframe. Every child is started through
//! the cancel-aware runner with a time limit, so a stuck driver is killed.
//!
//! [`probe_codecs`] tests each encoder with default settings (the result is
//! the encoder's verdict). [`probe_settings`] tests one set of settings,
//! including its advanced options; its result is for those settings only.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::encode_settings::{Deinterlace, VideoCodec, VideoSettings};
use crate::encoder_verdict::{EncoderProbe, Verdict, judge_frames, parse_frames, verdict_text};
use crate::error::{Result, TranscodeError};
use crate::ffmpeg_command::{keyframe_argument, video_codec_args, video_filter};
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_capture_limited;
use crate::job_events::CancelToken;
use crate::parallel_work::run_indexed;

/// Time limit of each probe run (the encode and the frame check).
pub const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// Time limit of each run of [`probe_settings`]. The settings may be a slow
/// preset (SVT-AV1 preset 0 takes several seconds per second of picture on
/// a slow CPU), so they get more time than the detection's default probe.
pub const SETTINGS_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
/// Probes running at the same time.
pub const PROBE_THREADS: usize = 4;
/// Test picture: 720x480, 25 frames a second, one second long.
const PROBE_SOURCE: &str = "testsrc2=size=720x480:rate=25:duration=1";
pub const PROBE_FRAMES: usize = 25;
/// Fewer frames than this count as a failed encode (lookahead flushes all others).
pub const MIN_FRAMES: usize = 20;
/// The keyframe is requested this far into the test picture.
pub const FORCED_AT: f64 = 0.5;
/// Probe runs started by this process, for unique output names.
static PROBE_RUNS: AtomicUsize = AtomicUsize::new(0);

/// Probes `codecs` with default settings (at most [`PROBE_THREADS`] at a
/// time) and returns the results in input order. Encoders ffmpeg does not
/// list are not run.
pub fn probe_codecs(
    tools: &FfmpegTools,
    codecs: &[VideoCodec],
    cancel: &CancelToken,
) -> Result<Vec<(VideoCodec, EncoderProbe)>> {
    run_indexed(codecs.len(), PROBE_THREADS, cancel, |i, token| {
        let codec = codecs[i];
        Ok((codec, probe_codec(tools, codec, token)?))
    })
}

/// Test encode of `settings` at its own bit depth (its advanced options
/// included). Only cancellation is an error; every other failure is the verdict.
pub fn probe_settings(
    tools: &FfmpegTools,
    settings: &VideoSettings,
    cancel: &CancelToken,
) -> Result<Verdict> {
    if !tools.encoders.contains(settings.codec.encoder()) {
        return Ok(Verdict::Refused("not in this ffmpeg build".into()));
    }
    if settings.ten_bit && !settings.codec.spec().supports(true) {
        return Ok(Verdict::Refused("this encoder has no 10-bit output".into()));
    }
    probe_one(tools, settings, cancel, SETTINGS_PROBE_TIMEOUT)
}

fn probe_codec(
    tools: &FfmpegTools,
    codec: VideoCodec,
    cancel: &CancelToken,
) -> Result<EncoderProbe> {
    if !tools.encoders.contains(codec.encoder()) {
        let why = Verdict::Refused("not in this ffmpeg build".into());
        return Ok(EncoderProbe {
            eight_bit: why.clone(),
            ten_bit: why,
        });
    }
    let eight_bit = probe_one(
        tools,
        &default_settings(codec, false),
        cancel,
        PROBE_TIMEOUT,
    )?;
    let ten_bit = if codec.spec().supports(true) {
        probe_one(tools, &default_settings(codec, true), cancel, PROBE_TIMEOUT)?
    } else {
        Verdict::Refused("this encoder has no 10-bit output".into())
    };
    Ok(EncoderProbe { eight_bit, ten_bit })
}

/// The default settings of `codec` at one bit depth.
fn default_settings(codec: VideoCodec, ten_bit: bool) -> VideoSettings {
    VideoSettings {
        codec,
        quality: codec.spec().quality.map_or(0, |q| q.default),
        preset: codec.default_preset().to_owned(),
        ten_bit,
        deinterlace: Deinterlace::Off,
        upscale: false,
        advanced: Default::default(),
    }
}

/// One test encode with `settings`; each of its two runs gets `limit`.
fn probe_one(
    tools: &FfmpegTools,
    settings: &VideoSettings,
    cancel: &CancelToken,
    limit: std::time::Duration,
) -> Result<Verdict> {
    let codec = settings.codec;
    let dir = std::env::temp_dir();
    let run = PROBE_RUNS.fetch_add(1, Ordering::Relaxed);
    let depth = if settings.ten_bit { 10 } else { 8 };
    let out = dir.join(format!(
        "idvd-probe-{}-{run}-{}-{depth}.mkv",
        std::process::id(),
        codec.name()
    ));
    let _cleanup = RemoveOnDrop(out.clone());
    match run_capture_limited(
        &tools.ffmpeg,
        &encode_args(settings, &out),
        &dir,
        cancel,
        Some(limit),
    ) {
        Ok(_) => {}
        Err(TranscodeError::Cancelled) => return Err(TranscodeError::Cancelled),
        Err(e) => return Ok(Verdict::Refused(verdict_text(&e))),
    };
    let frames =
        match run_capture_limited(&tools.ffprobe, &frame_args(&out), &dir, cancel, Some(limit)) {
            Ok(text) => parse_frames(&String::from_utf8_lossy(&text)),
            Err(TranscodeError::Cancelled) => return Err(TranscodeError::Cancelled),
            Err(e) => return Ok(Verdict::Refused(verdict_text(&e))),
        };
    Ok(judge_frames(&frames))
}

/// The encode: the same codec arguments, device and upload filter as a pack.
fn encode_args(settings: &VideoSettings, out: &Path) -> Vec<String> {
    let spec = settings.codec.spec();
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-v", "error"]
        .map(str::to_owned)
        .to_vec();
    a.extend(spec.device_args.iter().map(|s| (*s).to_owned()));
    a.extend(["-f", "lavfi", "-i", PROBE_SOURCE].map(str::to_owned));
    a.extend(["-vf".to_owned(), video_filter(settings, "null")]);
    a.extend(video_codec_args(settings));
    if let Some(times) = keyframe_argument(&[FORCED_AT]) {
        a.extend(["-force_key_frames".to_owned(), times]);
    }
    a.extend(["-an", "-sn", "-dn", "-f", "matroska"].map(str::to_owned));
    a.push(out.display().to_string());
    a
}

/// ffprobe: presentation time and keyframe flag of each video frame.
fn frame_args(file: &Path) -> Vec<String> {
    [
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "frame=pts_time,key_frame",
        "-of",
        "csv=p=0",
    ]
    .map(str::to_owned)
    .into_iter()
    .chain(std::iter::once(file.display().to_string()))
    .collect()
}

/// Deletes the probe's output file when the probe ends, however it ends.
struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
