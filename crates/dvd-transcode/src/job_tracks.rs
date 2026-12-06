//! Builds the audio and subtitle track files of a pack in `mux/`: audio
//! pieces joined with silence padding, VobSub pairs joined with timeline
//! timestamps. Returns them as mux tracks in disc order.

use std::collections::BTreeSet;
use std::path::Path;

use dvd_parser::Disc;
use dvd_parser::vob::DomainPlan;

use crate::audio_track_plan::plan_audio_tracks;
use crate::error::{Result, io_err};
use crate::extract::SegmentRecord;
use crate::ffmpeg_command::concat_args;
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_ffmpeg;
use crate::job_events::{CancelToken, EventSender};
use crate::matroska_mux::{MuxTrack, TrackKind, track_tag};
use crate::segment_encoder::EncodedSegment;
use crate::silence_padding::{silence_format, write_silence};
use crate::timeline_builder::Placement;
use crate::track_labels::{audio_attributes, coding_label, domain_label, stream_number};
use crate::vobsub_pair::write_track_pair;

/// Directory of the mux inputs, relative to the work directory.
pub const MUX_DIR: &str = "mux";

/// The built tracks and what padding cost.
#[derive(Debug, Clone, Default)]
pub struct BuiltTracks {
    pub tracks: Vec<MuxTrack>,
    pub padding_seconds: f64,
    pub padding_bytes: u64,
    /// Per audio track tag: (segment offset, disc audio start relative to
    /// the segment's first video frame) at every piece.
    pub joins: Vec<(String, Vec<(f64, f64)>)>,
}

/// Context the track builder needs.
#[derive(Debug, Clone, Copy)]
pub struct TrackInputs<'a> {
    pub tools: &'a FfmpegTools,
    pub work: &'a Path,
    pub disc: &'a Disc,
    pub plans: &'a [DomainPlan],
    pub records: &'a [&'a SegmentRecord],
    pub segments: &'a [EncodedSegment],
    pub placement: &'a Placement,
    /// Tags of the tracks left out.
    pub exclude: &'a BTreeSet<String>,
}

/// Builds every audio and subtitle track that is not left out.
pub fn build_tracks(
    i: &TrackInputs<'_>,
    events: &EventSender,
    cancel: &CancelToken,
) -> Result<BuiltTracks> {
    let mut built = BuiltTracks::default();
    let audio_plans = plan_audio_tracks(i.segments, i.placement);
    let main_domain = longest_title_domain(i.segments);
    let mut default_given = false;
    for plan in &audio_plans {
        let n = stream_number(plan.stream);
        if i.exclude
            .contains(&track_tag(&plan.domain, TrackKind::Audio, n))
        {
            continue;
        }
        let stem = format!("{MUX_DIR}/{}", plan.stem);
        if plan.silence_seconds > 0.0 {
            let format = silence_format(&plan.format)?;
            let file = format!("{stem}.silence.mka");
            let kbps = write_silence(
                i.tools,
                i.work,
                &format,
                plan.silence_seconds,
                &file,
                cancel,
            )?;
            let bytes = std::fs::metadata(i.work.join(&file)).map_or(0, |m| m.len());
            built.padding_seconds += plan.trailing_silence;
            built.padding_bytes += bytes;
            events.info(format!(
                "{}: {:.1} s silence ({}, {}), {bytes} bytes",
                plan.stem,
                plan.silence_seconds,
                format.encoder,
                kbps.map_or_else(|| "lossless".to_owned(), |k| format!("{k} kbit/s"))
            ));
        }
        let list = format!("{stem}.ffconcat");
        std::fs::write(i.work.join(&list), &plan.list).map_err(io_err(&i.work.join(&list)))?;
        let out = format!("{stem}.mka");
        run_ffmpeg(
            &i.tools.ffmpeg,
            &concat_args(&list, &out),
            i.work,
            cancel,
            &mut |_| {},
        )?;
        let attrs = audio_attributes(i.disc, i.plans, &plan.domain, n);
        let default = !default_given && main_domain.as_deref() == Some(plan.domain.as_str());
        default_given |= default;
        let track = MuxTrack {
            kind: TrackKind::Audio,
            domain: plan.domain.clone(),
            stream: n,
            input: out,
            offset: Some(plan.start),
            language: attrs.and_then(|a| a.language.clone()),
            title: format!(
                "{} audio {n} ({})",
                domain_label(&plan.domain),
                coding_label(plan.stream, attrs)
            ),
            default,
        };
        built.joins.push((track.tag(), plan.joins.clone()));
        built.tracks.push(track);
    }
    build_subtitles(i, &mut built, events)?;
    Ok(built)
}

/// Joins the title domains' VobSub pairs, one track per (domain, stream).
fn build_subtitles(
    i: &TrackInputs<'_>,
    built: &mut BuiltTracks,
    events: &EventSender,
) -> Result<()> {
    let mut keys: Vec<(String, u8, Option<String>)> = Vec::new();
    for r in i.records {
        for s in &r.subpictures {
            let tag = track_tag(&r.domain, TrackKind::Subtitle, s.stream);
            if !i.exclude.contains(&tag) && !keys.iter().any(|k| k.0 == r.domain && k.1 == s.stream)
            {
                keys.push((r.domain.clone(), s.stream, s.language.clone()));
            }
        }
    }
    for (domain, stream, language) in keys {
        let mut files = Vec::new();
        for (n, (r, enc)) in i.records.iter().zip(i.segments).enumerate() {
            let Some(s) = r
                .subpictures
                .iter()
                .find(|s| r.domain == domain && s.stream == stream)
            else {
                continue;
            };
            let origin = f64::from(r.origin_ptm.unwrap_or(0)) / 90_000.0;
            let shift = i.placement.offset(n) + origin - enc.video_start;
            files.push((
                format!("segments/{}", s.idx),
                format!("segments/{}", s.sub),
                shift,
            ));
        }
        let stem = format!("{MUX_DIR}/s-{domain}-sp{stream}");
        for w in write_track_pair(i.work, &files, &stem)? {
            events.warning(format!("{stem}: {w}"));
        }
        built.tracks.push(MuxTrack {
            kind: TrackKind::Subtitle,
            domain: domain.clone(),
            stream,
            input: format!("{stem}.idx"),
            offset: None,
            language,
            title: format!("{} subpicture {stream}", domain_label(&domain)),
            default: false,
        });
    }
    Ok(())
}

/// Title domain with the most encoded time; its first audio track is the
/// default for players without the DVD VM.
fn longest_title_domain(segments: &[EncodedSegment]) -> Option<String> {
    let mut best: Option<(&str, f64)> = None;
    for s in segments
        .iter()
        .filter(|s| s.domain.ends_with('t') && !s.audio.is_empty())
    {
        let total: f64 = segments
            .iter()
            .filter(|o| o.domain == s.domain)
            .map(|o| o.video_end - o.video_start)
            .sum();
        if best.is_none_or(|(_, t)| total > t) {
            best = Some((&s.domain, total));
        }
    }
    best.map(|(d, _)| d.to_owned())
}
