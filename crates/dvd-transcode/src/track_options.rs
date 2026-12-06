//! Per-track pack options: tracks left out of the output and audio tracks
//! whose codec differs from the format-wide choice.
//!
//! Both are keyed by the track tag (`vts1t/audio/0`, `vts1t/subpicture/2`,
//! [`track_tag`]). A left-out audio track is still encoded with its
//! segment (cheap, and the encode fingerprint stays the same) but is not
//! muxed; the manifest's track map then has no entry for it.

use std::collections::BTreeSet;

use dvd_parser::vob::ElementaryStream;

use crate::encode_settings::{AudioCodec, AudioSettings};
use crate::error::{Result, TranscodeError};
use crate::extract::SegmentRecord;
use crate::job_events::EventSender;
use crate::matroska_mux::{TrackKind, track_tag};
use crate::track_labels::stream_number;

impl AudioCodec {
    pub const ALL: [AudioCodec; 4] = [Self::Copy, Self::Flac, Self::Opus, Self::Aac];

    pub fn name(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Flac => "flac",
            Self::Opus => "opus",
            Self::Aac => "aac",
        }
    }

    /// Codecs a stream can become: LPCM cannot be copied into Matroska,
    /// AC3/DTS/MPEG audio is never turned into FLAC.
    pub fn allowed_for(lpcm: bool) -> [AudioCodec; 3] {
        if lpcm {
            [Self::Flac, Self::Opus, Self::Aac]
        } else {
            [Self::Copy, Self::Opus, Self::Aac]
        }
    }
}

impl AudioSettings {
    /// Codec of physical audio `stream` of `domain`: the per-track override
    /// when there is one, else the format-wide choice.
    pub fn codec_for(&self, domain: &str, stream: ElementaryStream) -> AudioCodec {
        let tag = track_tag(domain, TrackKind::Audio, stream_number(stream));
        match (self.track_codecs.get(&tag), stream) {
            (Some(&codec), _) => codec,
            (None, ElementaryStream::Lpcm(_)) => self.lpcm,
            (None, _) => self.compressed,
        }
    }

    /// The settings as far as `domain`'s segments are concerned (overrides
    /// of other domains dropped), so that changing one domain's track does
    /// not re-encode the others.
    pub fn for_domain(&self, domain: &str) -> AudioSettings {
        let prefix = format!("{domain}/");
        let mut s = self.clone();
        s.track_codecs.retain(|tag, _| tag.starts_with(&prefix));
        s
    }
}

/// Parses `TAG=CODEC` (`vts1t/audio/0=opus`).
pub fn parse_track_codec(s: &str) -> std::result::Result<(String, AudioCodec), String> {
    let (tag, codec) = s
        .split_once('=')
        .ok_or_else(|| format!("expected TAG=CODEC, got {s:?}"))?;
    Ok((tag.trim().to_owned(), codec.trim().parse()?))
}

/// Checks the per-track options against the extracted segments: an
/// override must suit its stream's format (an error), and a tag that names
/// no track of the pack is reported as a warning.
pub fn check_track_options(
    records: &[&SegmentRecord],
    audio: &AudioSettings,
    exclude: &BTreeSet<String>,
    events: &EventSender,
) -> Result<()> {
    let mut known: BTreeSet<String> = BTreeSet::new();
    for r in records {
        for &s in &r.streams {
            let lpcm = matches!(s, ElementaryStream::Lpcm(_));
            let n = match s {
                ElementaryStream::Ac3(n)
                | ElementaryStream::Dts(n)
                | ElementaryStream::Lpcm(n)
                | ElementaryStream::MpegAudio(n) => n,
                _ => continue,
            };
            let tag = track_tag(&r.domain, TrackKind::Audio, n);
            if let Some(&codec) = audio.track_codecs.get(&tag)
                && !AudioCodec::allowed_for(lpcm).contains(&codec)
            {
                return Err(TranscodeError::Settings(format!(
                    "track {tag} is {} audio and cannot become {}",
                    if lpcm { "LPCM" } else { "AC3/DTS/MPEG" },
                    codec.name()
                )));
            }
            known.insert(tag);
        }
        for s in &r.subpictures {
            known.insert(track_tag(&r.domain, TrackKind::Subtitle, s.stream));
        }
    }
    for tag in audio.track_codecs.keys().chain(exclude) {
        if !known.contains(tag) {
            events.warning(format!("track option {tag}: no such track in this pack"));
        }
    }
    Ok(())
}
