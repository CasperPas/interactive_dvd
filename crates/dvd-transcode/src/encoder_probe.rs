//! Encoder probe: a one-second test encode with each listed encoder, run
//! with the same arguments a pack uses (`video_codec_args`, the device and
//! upload filter, a forced keyframe mid-way), then checked with ffprobe.
//!
//! An encoder is usable at a bit depth when the encode finishes in time, has
//! its frames, and keeps the forced keyframe. Every child is started through
//! the cancel-aware runner with a time limit, so a stuck driver is killed.

use std::path::{Path, PathBuf};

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
/// Probes running at the same time.
pub const PROBE_THREADS: usize = 4;
/// Test picture: 720x480, 25 frames a second, one second long.
const PROBE_SOURCE: &str = "testsrc2=size=720x480:rate=25:duration=1";
pub const PROBE_FRAMES: usize = 25;
/// Fewer frames than this count as a failed encode (lookahead flushes all others).
pub const MIN_FRAMES: usize = 20;
/// The keyframe is requested this far into the test picture.
pub const FORCED_AT: f64 = 0.5;

/// Probes `codecs` (at most [`PROBE_THREADS`] at a time) and returns the
/// results in input order. Encoders ffmpeg does not list are not run.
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
    let eight_bit = probe_one(tools, codec, false, cancel)?;
    let ten_bit = if codec.spec().supports(true) {
        probe_one(tools, codec, true, cancel)?
    } else {
        Verdict::Refused("this encoder has no 10-bit output".into())
    };
    Ok(EncoderProbe { eight_bit, ten_bit })
}

/// One test encode at one bit depth. Only cancellation is an error; every
/// other failure is the verdict.
fn probe_one(
    tools: &FfmpegTools,
    codec: VideoCodec,
    ten_bit: bool,
    cancel: &CancelToken,
) -> Result<Verdict> {
    let settings = VideoSettings {
        codec,
        quality: codec.spec().quality.map_or(0, |q| q.default),
        preset: codec.default_preset().to_owned(),
        ten_bit,
        deinterlace: Deinterlace::Off,
        upscale: false,
    };
    let dir = std::env::temp_dir();
    let depth = if ten_bit { 10 } else { 8 };
    let out = dir.join(format!(
        "idvd-probe-{}-{}-{depth}.mkv",
        std::process::id(),
        codec.name()
    ));
    let _cleanup = RemoveOnDrop(out.clone());
    match run_capture_limited(
        &tools.ffmpeg,
        &encode_args(&settings, &out),
        &dir,
        cancel,
        Some(PROBE_TIMEOUT),
    ) {
        Ok(_) => {}
        Err(TranscodeError::Cancelled) => return Err(TranscodeError::Cancelled),
        Err(e) => return Ok(Verdict::Refused(verdict_text(&e))),
    };
    let frames = match run_capture_limited(
        &tools.ffprobe,
        &frame_args(&out),
        &dir,
        cancel,
        Some(PROBE_TIMEOUT),
    ) {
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
