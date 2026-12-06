//! Silence in an audio track's own format (codec, rate, layout), used to
//! pad the track after its data. Lossy codecs get the lowest bitrate the
//! encoder accepts for the layout, so padding costs little space.

use std::path::Path;

use crate::error::{Result, TranscodeError};
use crate::ffmpeg_command::{common_args, strings};
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_ffmpeg;
use crate::job_events::CancelToken;
use crate::segment_encoder::EncodedAudio;

/// Bitrates tried in order (kbit/s) until the encoder accepts one.
const BITRATES: [u32; 9] = [32, 48, 64, 96, 128, 192, 256, 384, 448];

/// The silence format matching an encoded piece.
pub fn silence_format(a: &EncodedAudio) -> Result<SilenceFormat> {
    let encoder = match a.codec.as_str() {
        "ac3" => "ac3",
        "dts" => "dca",
        "mp1" | "mp2" => "mp2",
        "mp3" => "libmp3lame",
        "flac" => "flac",
        "opus" => "libopus",
        "aac" => "aac",
        other => {
            return Err(TranscodeError::Settings(format!(
                "no silence encoder for audio codec {other}"
            )));
        }
    };
    let lossless = encoder == "flac";
    Ok(SilenceFormat {
        encoder: encoder.to_owned(),
        sample_rate: a.sample_rate,
        channel_layout: a.channel_layout.clone(),
        sample_fmt: lossless.then(|| a.sample_fmt.trim_end_matches('p').to_owned()),
    })
}

/// Writes `seconds` of silence to `out` (relative to `work`); returns the
/// bitrate used (`None` for lossless).
pub fn write_silence(
    tools: &FfmpegTools,
    work: &Path,
    format: &SilenceFormat,
    seconds: f64,
    out: &str,
    cancel: &CancelToken,
) -> Result<Option<u32>> {
    if format.encoder == "flac" {
        let args = silence_args(format, seconds, None, out);
        run_ffmpeg(&tools.ffmpeg, &args, work, cancel, &mut |_| {})?;
        return Ok(None);
    }
    let mut last = None;
    for kbps in BITRATES {
        let args = silence_args(format, seconds, Some(kbps), out);
        match run_ffmpeg(&tools.ffmpeg, &args, work, cancel, &mut |_| {}) {
            Ok(()) => return Ok(Some(kbps)),
            Err(TranscodeError::Cancelled) => return Err(TranscodeError::Cancelled),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| TranscodeError::Settings("no silence bitrate accepted".into())))
}

/// Silence in the format of an audio track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SilenceFormat {
    /// ffmpeg encoder (`ac3`, `flac`, ...).
    pub encoder: String,
    pub sample_rate: u32,
    /// ffmpeg channel layout name (`stereo`, `5.1(side)`, ...).
    pub channel_layout: String,
    /// Sample format for lossless encoders (`s16`, `s32`), else `None`.
    pub sample_fmt: Option<String>,
}

/// `seconds` of silence encoded like the track, at `bitrate_kbps` when the
/// encoder takes a bitrate.
pub fn silence_args(
    f: &SilenceFormat,
    seconds: f64,
    bitrate_kbps: Option<u32>,
    out: &str,
) -> Vec<String> {
    let mut a = common_args();
    let source = format!("anullsrc=r={}:cl={}", f.sample_rate, f.channel_layout);
    a.extend(strings(&["-f", "lavfi", "-i", &source]));
    a.extend(strings(&[
        "-t",
        &format!("{seconds:.3}"),
        "-c:a",
        &f.encoder,
    ]));
    if f.encoder == "dca" {
        a.extend(strings(&["-strict", "-2"]));
    }
    if let Some(fmt) = &f.sample_fmt {
        a.extend(strings(&["-sample_fmt", fmt]));
    }
    if let Some(kbps) = bitrate_kbps {
        a.extend(strings(&["-b:a", &format!("{kbps}k")]));
    }
    a.extend(strings(&["-f", "matroska", out]));
    a
}
