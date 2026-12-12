//! Command-line options of `pack` and their translation into pack settings.

use std::path::PathBuf;

use clap::Args;
use dvd_core::manifest::{FirstPlayTarget, StructureOptions};
use dvd_transcode::track_options::parse_track_codec;
use dvd_transcode::{
    AudioCodec, AudioSettings, Deinterlace, FfmpegTools, Preset, VideoCodec, VideoSettings,
};

/// Options of `pack`. A preset sets every video/audio option; the explicit
/// options override it.
#[derive(Debug, Clone, Args)]
pub struct PackArgs {
    /// VIDEO_TS folder, a folder containing one, or an ISO 9660 or Nero NRG image.
    #[arg(required_unless_present_any = ["list_presets", "list_encoders", "list_encoder_options"])]
    pub source: Option<PathBuf>,
    /// Output `.mkv`.
    #[arg(short, long, required_unless_present_any = ["list_presets", "list_encoders", "list_encoder_options"])]
    pub output: Option<PathBuf>,
    /// Work directory, reused by a rerun to resume [default: `<output>.work`
    /// beside the output, e.g. `film.work` for `film.mkv`]. A folder made
    /// for another disc is refused. The default folder is removed after a
    /// successful pack; a folder given here is kept.
    #[arg(long)]
    pub work: Option<PathBuf>,
    /// ffmpeg binary or its folder (default: the bundled copy, then PATH).
    #[arg(long)]
    pub ffmpeg: Option<PathBuf>,
    /// List the presets usable with the detected ffmpeg and exit.
    #[arg(long)]
    pub list_presets: bool,
    /// List every video encoder with its probe result (8-bit, 10-bit, or
    /// the reason it is not usable here) and exit.
    #[arg(long, conflicts_with = "list_presets")]
    pub list_encoders: bool,
    /// archival-av1 | fast-hevc-hardware | balanced-upscale.
    #[arg(long, default_value = "archival-av1")]
    pub preset: Preset,
    /// Video encoder by name, as `--list-encoders` shows it (e.g. svt-av1, hevc-nvenc, x265).
    #[arg(long)]
    pub video_codec: Option<VideoCodec>,
    /// CRF / constant quality (lower is better; hevc-videotoolbox maps it to its 1..100 scale).
    #[arg(long)]
    pub quality: Option<u8>,
    /// Encoder speed preset (SVT-AV1 0..13, x265 slow/medium/..., NVENC p1..p7).
    #[arg(long)]
    pub speed: Option<String>,
    /// 10-bit output (true/false).
    #[arg(long)]
    pub ten_bit: Option<bool>,
    /// off | yadif | bwdif.
    #[arg(long)]
    pub deinterlace: Option<Deinterlace>,
    /// Scale to 1080 lines with square pixels (true/false).
    #[arg(long)]
    pub upscale: Option<bool>,
    /// AC3/DTS/MPEG audio: copy | opus | aac.
    #[arg(long, default_value = "copy")]
    pub audio: AudioCodec,
    /// LPCM audio: flac | opus | aac.
    #[arg(long, default_value = "flac")]
    pub lpcm: AudioCodec,
    /// Bitrate of Opus/AAC re-encodes, kbit/s.
    #[arg(long, default_value_t = 192)]
    pub audio_bitrate: u32,
    /// Per-track audio codec, `TAG=CODEC` (e.g. `vts1t/audio/1=opus`;
    /// repeatable; tags as `DVD_TRACK` in the output).
    #[arg(long = "track-audio", value_name = "TAG=CODEC", value_parser = parse_track_codec)]
    pub track_audio: Vec<(String, AudioCodec)>,
    /// Leave a track out, e.g. `vts1t/audio/1` or `vts1t/subpicture/0`
    /// (repeatable).
    #[arg(long = "exclude-track", value_name = "TAG")]
    pub exclude_tracks: Vec<String>,
    /// Segments encoded at the same time.
    #[arg(long, default_value_t = 1)]
    pub jobs: usize,
    /// Leave out disc title N (repeatable).
    #[arg(long = "skip-title", value_name = "N")]
    pub skip_titles: Vec<u8>,
    /// Leave out a PGC by manifest key, e.g. `vts1m/lu1/pgc3` (repeatable).
    #[arg(long = "skip-pgc", value_name = "KEY")]
    pub skip_pgcs: Vec<String>,
    /// Advanced option of the video encoder, `ID=VALUE` (repeatable; IDs as
    /// `--list-encoder-options` shows them). `ffmpeg:NAME=VALUE` passes an
    /// extra ffmpeg option, when ffmpeg lists it for the encoder.
    #[arg(long = "encoder-option", value_name = "ID=VALUE", value_parser = parse_encoder_option)]
    pub encoder_options: Vec<(String, String)>,
    /// List the advanced options of an encoder (its name, or `all`) and exit.
    #[arg(
        long,
        value_name = "CODEC",
        num_args = 0..=1,
        default_missing_value = "all",
        conflicts_with_all = ["list_presets", "list_encoders"],
    )]
    pub list_encoder_options: Option<String>,
    /// New first-play target: `title:N`, `menu:vmgm:<menu>`,
    /// `menu:vts<N>:<menu>` or `vmgm-pgc:N` (`<menu>`: root, title, chapter,
    /// audio, subpicture, angle or an id 2..7).
    #[arg(long)]
    pub first_play: Option<String>,
}

/// `ID=VALUE` of `--encoder-option`. The value is checked later, against
/// the encoder, before the pack starts.
pub fn parse_encoder_option(text: &str) -> Result<(String, String), String> {
    let (id, value) = text
        .split_once('=')
        .ok_or_else(|| format!("{text:?} is not ID=VALUE"))?;
    if id.is_empty() {
        return Err(format!("{text:?} has no option ID"));
    }
    Ok((id.to_owned(), value.to_owned()))
}

impl PackArgs {
    /// Encoders to probe before the settings are read: the preset's
    /// candidates and the one chosen with `--video-codec`.
    pub fn codecs_to_probe(&self) -> Vec<VideoCodec> {
        let mut codecs = self.preset.candidate_codecs().to_vec();
        codecs.extend(self.video_codec);
        codecs
    }

    /// Video and audio settings: the preset, then the explicit overrides.
    pub fn settings(&self, tools: &FfmpegTools) -> anyhow::Result<(VideoSettings, AudioSettings)> {
        let (mut video, _) = self.preset.settings(tools).ok_or_else(|| {
            anyhow::anyhow!(
                "preset {} is not usable with ffmpeg {} (see --list-presets)",
                self.preset.name(),
                tools.version
            )
        })?;
        if let Some(codec) = self.video_codec {
            video.codec = codec;
            video.preset = codec.default_preset().to_owned();
        }
        if let Some(q) = self.quality {
            video.quality = q;
        }
        if let Some(s) = &self.speed {
            video.preset.clone_from(s);
        }
        if let Some(t) = self.ten_bit {
            video.ten_bit = t;
        }
        if let Some(d) = self.deinterlace {
            video.deinterlace = d;
        }
        if let Some(u) = self.upscale {
            video.upscale = u;
        }
        for (id, value) in &self.encoder_options {
            if video.advanced.insert(id.clone(), value.clone()).is_some() {
                anyhow::bail!("--encoder-option {id} is given twice");
            }
        }
        let audio = AudioSettings {
            compressed: self.audio,
            lpcm: self.lpcm,
            bitrate_kbps: self.audio_bitrate,
            track_codecs: self.track_audio.iter().cloned().collect(),
        };
        Ok((video, audio))
    }

    pub fn structure(&self) -> anyhow::Result<StructureOptions> {
        let first_play = self
            .first_play
            .as_deref()
            .map(str::parse::<FirstPlayTarget>)
            .transpose()
            .map_err(anyhow::Error::msg)?;
        Ok(StructureOptions {
            skip_titles: self.skip_titles.clone(),
            skip_pgcs: self.skip_pgcs.clone(),
            first_play,
        })
    }
}
