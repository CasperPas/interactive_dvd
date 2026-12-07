//! Measurement of an encoded segment with ffprobe: video extent and
//! keyframes, and each audio piece's extent and format.

use std::path::Path;

use dvd_parser::vob::ElementaryStream;

use crate::error::{Result, TranscodeError};
use crate::extract::SegmentRecord;
use crate::ffmpeg_locator::FfmpegTools;
use crate::job_events::CancelToken;
use crate::segment_encoder::{EncodedAudio, EncodedSegment};
use crate::timestamp_probe::{extent, keyframes, probe_json, probe_packets};

/// Audio streams of a segment with their ffmpeg stream id in the program
/// stream and a file label (`ac3-0`, `lpcm-1`, ...).
pub fn audio_streams(r: &SegmentRecord) -> Vec<(ElementaryStream, u32, String)> {
    r.streams
        .iter()
        .filter_map(|&s| {
            let (id, kind, n) = match s {
                ElementaryStream::Ac3(n) => (0x80 + u32::from(n), "ac3", n),
                ElementaryStream::Dts(n) => (0x88 + u32::from(n), "dts", n),
                ElementaryStream::Lpcm(n) => (0xA0 + u32::from(n), "lpcm", n),
                ElementaryStream::MpegAudio(n) => (0x1C0 + u32::from(n), "mpa", n),
                _ => return None,
            };
            Some((s, id, format!("{kind}-{n}")))
        })
        .collect()
}

/// Fills the measured fields of `done` from its video file and the audio
/// `files` (stream, path relative to `work`).
pub fn measure_segment(
    tools: &FfmpegTools,
    work: &Path,
    done: &mut EncodedSegment,
    files: &[(ElementaryStream, String)],
    cancel: &CancelToken,
) -> Result<()> {
    let packets = probe_packets(tools, work, &done.video_file, "v:0", cancel)?;
    let video = extent(&packets).ok_or_else(|| TranscodeError::Probe {
        file: done.video_file.clone(),
        message: "no video packets".into(),
    })?;
    done.video_start = video.start;
    done.video_end = video.end;
    done.keyframes = keyframes(&packets);
    done.audio.clear();
    for (stream, file) in files {
        let packets = probe_packets(tools, work, file, "a:0", cancel)?;
        let Some(span) = extent(&packets) else {
            continue; // the stream was listed but held no decodable packet
        };
        let info = probe_json(tools, work, file, cancel)?;
        let s = &info["streams"][0];
        let text = |k: &str| s[k].as_str().unwrap_or_default().to_owned();
        done.audio.push(EncodedAudio {
            stream: *stream,
            file: file.clone(),
            start: span.start,
            end: span.end,
            codec: text("codec_name"),
            sample_rate: text("sample_rate").parse().unwrap_or(48_000),
            channel_layout: match text("channel_layout") {
                l if l.is_empty() => default_layout(s["channels"].as_u64().unwrap_or(2)),
                l => l,
            },
            sample_fmt: text("sample_fmt"),
        });
    }
    Ok(())
}

/// ffmpeg's default layout name for a channel count.
fn default_layout(channels: u64) -> String {
    match channels {
        1 => "mono",
        2 => "stereo",
        3 => "2.1",
        4 => "quad",
        5 => "5.0",
        6 => "5.1",
        7 => "6.1",
        _ => "7.1",
    }
    .to_owned()
}
