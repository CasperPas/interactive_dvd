//! `PackJob`: DVD source -> one interactive `.mkv`.
//!
//! plan -> extract -> encode -> measure -> manifest -> mux -> verify, in a
//! work directory that a rerun resumes from (extracted segments and encoded
//! segments with unchanged settings are reused; joining and muxing are
//! redone, they are cheap). A work directory made for another disc is
//! refused. A successful pack removes its work directory unless told to keep
//! it. Progress goes out as [`PackEvent`]s; a
//! [`CancelToken`] stops the job and any running ffmpeg.

use dvd_core::manifest::{apply_structure, build_navigation};

use crate::encode_presets::{check_settings, check_settings_probed};
use crate::encoder_options::validate_advanced;
use crate::encoder_probe::probe_settings;
use crate::error::{Result, TranscodeError, io_err};
use crate::extract::extract_work_dir;
use crate::ffmpeg_command::concat_args;
use crate::ffmpeg_locator::FfmpegTools;
use crate::ffmpeg_process::run_ffmpeg;
use crate::job_events::{CancelToken, EventSender, PackEvent, PackStage};
use crate::job_manifest::{ManifestInputs, prepare_mux};
use crate::job_options::{PackOptions, PackSummary};
use crate::job_segments::{
    EncodeChoices, encode_all, plan_frame_rates, plan_geometry, select_segments,
};
use crate::job_tracks::{MUX_DIR, TrackInputs, build_tracks};
use crate::matroska_mux::mux_args;
use crate::segment_encoder::nav_span;
use crate::structure_check::check_navigation;
use crate::timeline_builder::{Placement, measure_cells, video_concat_list};
use crate::timestamp_probe::{keyframes, probe_packets};
use crate::track_labels::source_title;
use crate::track_options::check_track_options;
use crate::verify_output::{VerifyInputs, verify_output};
use crate::work_dir_cleanup::remove_work_dir;

/// One pack of one disc.
#[derive(Debug, Clone)]
pub struct PackJob {
    options: PackOptions,
}

impl PackJob {
    pub fn new(options: PackOptions) -> Self {
        Self { options }
    }

    pub fn options(&self) -> &PackOptions {
        &self.options
    }

    /// Runs the whole pipeline. Blocks; run it on a worker thread and read
    /// the events from the channel behind `events`.
    pub fn run(&self, events: &EventSender, cancel: &CancelToken) -> Result<PackSummary> {
        let o = &self.options;
        let work = o.work_dir.as_path();
        events.send(PackEvent::Stage(PackStage::Parsing));
        let mut tools = FfmpegTools::locate(o.ffmpeg.as_deref())?;
        events.info(format!(
            "ffmpeg {} at {}",
            tools.version,
            tools.ffmpeg.display()
        ));
        // Settings without advanced options use the encoder's cached default
        // probe; with options, the test encode of these exact settings decides.
        if o.video.advanced.is_empty() {
            tools.probe_encoders(&[o.video.codec], cancel)?;
            check_settings(&tools, &o.video, &o.audio)?;
        } else {
            tools.read_encoder_options(o.video.codec)?;
            validate_advanced(&o.video, tools.encoder_option_names(o.video.codec))
                .map_err(TranscodeError::Settings)?;
            let probe = probe_settings(&tools, &o.video, cancel)?;
            check_settings_probed(&tools, &o.video, &o.audio, &probe)?;
        }
        let source = dvd_parser::open(&o.source)?;
        let disc = dvd_parser::parse_disc(source.as_ref())?;
        disc.warnings.iter().for_each(|w| events.warning(w.clone()));
        let mut nav = build_navigation(&disc);
        let removed = apply_structure(&mut nav, &o.structure)?;
        if !removed.is_empty() {
            events.info(format!("structure options remove {} PGC(s)", removed.len()));
        }
        for problem in check_navigation(&nav) {
            events.warning(format!("navigation check: {problem}"));
        }

        cancel.check()?;
        events.send(PackEvent::Stage(PackStage::Extracting));
        // Claims the work directory for this disc first (refusing one made
        // for another disc), so nothing is written into a foreign one.
        let extraction = extract_work_dir(source.as_ref(), &disc, work, events, cancel)?;
        std::fs::create_dir_all(work.join(MUX_DIR)).map_err(io_err(work))?;
        let records = &extraction.report.records;
        let chosen = select_segments(records, &nav);
        events.info(format!(
            "encoding {} of {} segments",
            chosen.len(),
            records.len()
        ));
        check_track_options(&chosen, &o.audio, &o.exclude_tracks, events)?;
        events.send(PackEvent::EncodePlan {
            segments: chosen
                .iter()
                .map(|r| {
                    let (start, end) = nav_span(r);
                    (r.name.clone(), (end - start).max(0.0))
                })
                .collect(),
        });
        let geometry = plan_geometry(&extraction.plans, &chosen, o.video.upscale);
        let frame_rates = plan_frame_rates(&extraction.plans);

        events.send(PackEvent::Stage(PackStage::Encoding));
        let (segments, resumed) = encode_all(
            &tools,
            work,
            &chosen,
            &EncodeChoices {
                geometry: &geometry,
                frames_per_second: &frame_rates,
                video: &o.video,
                audio: &o.audio,
                source: &extraction.source.key(),
                jobs: o.jobs,
            },
            events,
            cancel,
        )?;

        events.send(PackEvent::Stage(PackStage::Measuring));
        let placement = Placement::plan(&segments);
        let list = format!("{MUX_DIR}/video.ffconcat");
        std::fs::write(work.join(&list), video_concat_list(&segments)).map_err(io_err(work))?;
        let video = format!("{MUX_DIR}/video.mkv");
        run_ffmpeg(
            &tools.ffmpeg,
            &concat_args(&list, &video),
            work,
            cancel,
            &mut |_| {},
        )?;
        let joined = keyframes(&probe_packets(&tools, work, &video, "v:0", cancel)?);
        let timeline = measure_cells(&segments, &placement, &joined)
            .map_err(crate::TranscodeError::Timeline)?;
        events.info(format!(
            "timeline {:.3} s, {} cells, every cell start on a keyframe of the joined video",
            placement.end(),
            timeline.len()
        ));

        cancel.check()?;
        events.send(PackEvent::Stage(PackStage::Muxing));
        let tracks = build_tracks(
            &TrackInputs {
                tools: &tools,
                work,
                disc: &disc,
                plans: &extraction.plans,
                records: &chosen,
                segments: &segments,
                placement: &placement,
                exclude: &o.exclude_tracks,
            },
            events,
            cancel,
        )?;
        let title = source_title(&disc, &o.source);
        let prepared = prepare_mux(&ManifestInputs {
            tools: &tools,
            work,
            source: source.as_ref(),
            disc: &disc,
            structure: &o.structure,
            records,
            timeline: &timeline,
            geometry: &geometry,
            tracks: &tracks,
            source_title: &title,
            cancel,
        })?;
        let output = std::path::absolute(&o.output).map_err(io_err(&o.output))?;
        if let Some(dir) = output.parent() {
            std::fs::create_dir_all(dir).map_err(io_err(dir))?;
        }
        let part = crate::error::part_path(&output);
        let total = placement.end();
        let args = mux_args(&prepared.plan, &part.to_string_lossy(), false);
        run_ffmpeg(&tools.ffmpeg, &args, work, cancel, &mut |p| {
            events.send(PackEvent::Mux {
                done_seconds: p.out_time.unwrap_or(0.0).clamp(0.0, total),
                total_seconds: total,
            });
        })?;

        events.send(PackEvent::Stage(PackStage::Verifying));
        let (checks, drift) = verify_output(&VerifyInputs {
            tools: &tools,
            work,
            file: &part,
            manifest: &prepared.manifest,
            plan: &prepared.plan,
            chapters: prepared.chapters,
            joins: &tracks.joins,
            cancel,
        })?;
        checks.iter().for_each(|c| events.info(c.clone()));
        std::fs::rename(&part, &output).map_err(io_err(&output))?;
        // The output is complete and checked from here on: leftovers are
        // worth a warning, not a failed pack.
        if !o.keep_work_dir {
            match remove_work_dir(work) {
                Ok(true) => events.info(format!("removed the work folder {}", work.display())),
                Ok(false) => events.warning(format!(
                    "the work folder {} holds other files and was kept",
                    work.display()
                )),
                Err(e) => events.warning(format!("the work folder was not removed: {e}")),
            }
        }
        let count = |k| tracks.tracks.iter().filter(|t| t.kind == k).count();
        Ok(PackSummary {
            size_bytes: std::fs::metadata(&output).map_or(0, |m| m.len()),
            output,
            duration_seconds: total,
            segments_encoded: segments.len() - resumed,
            segments_resumed: resumed,
            cells: timeline.len(),
            chapters: prepared.chapters,
            audio_tracks: count(crate::matroska_mux::TrackKind::Audio),
            subtitle_tracks: count(crate::matroska_mux::TrackKind::Subtitle),
            padding_seconds: tracks.padding_seconds,
            padding_bytes: tracks.padding_bytes,
            max_join_drift_ms: drift,
            checks,
        })
    }
}
