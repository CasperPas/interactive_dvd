//! `pack`: DVD-Video source -> one interactive `.mkv` through
//! [`dvd_transcode::PackJob`]. Ctrl-C cancels: ffmpeg is stopped and the
//! work directory keeps every finished segment for the next run.

use anyhow::Context;
use dvd_transcode::{
    CancelToken, EventSender, FfmpegTools, PackJob, PackOptions, Preset, TranscodeError, Verdict,
    VideoCodec, default_work_dir,
};

use super::encoder_option_listing::print_encoder_options;
use super::event_printer::EventPrinter;
use super::pack_args::PackArgs;

/// Runs the `pack` subcommand.
pub fn run(args: &PackArgs) -> anyhow::Result<()> {
    if let Some(selected) = &args.list_encoder_options {
        return print_encoder_options(selected);
    }
    let mut tools = FfmpegTools::locate(args.ffmpeg.as_deref())?;
    let cancel = CancelToken::new();
    let on_ctrl_c = cancel.clone();
    ctrlc::set_handler(move || on_ctrl_c.cancel()).context("installing the Ctrl-C handler")?;
    if args.list_encoders || args.list_presets {
        tools.probe_encoders(&VideoCodec::ALL, &cancel)?;
    } else {
        tools.probe_encoders(&args.codecs_to_probe(), &cancel)?;
    }
    if args.list_encoders {
        print_encoders(&tools);
        return Ok(());
    }
    if args.list_presets {
        for p in Preset::ALL {
            let state = match p.settings(&tools) {
                Some((v, _)) => format!("available ({})", v.codec.name()),
                None => "not available with this ffmpeg".to_owned(),
            };
            println!("{:<20} {:<22} {state}", p.name(), p.label());
        }
        return Ok(());
    }
    let (video, audio) = args.settings(&tools)?;
    let (Some(source), Some(output)) = (&args.source, &args.output) else {
        anyhow::bail!("pack needs a SOURCE and --output");
    };
    let options = PackOptions {
        source: source.clone(),
        output: output.clone(),
        work_dir: args
            .work
            .clone()
            .unwrap_or_else(|| default_work_dir(output)),
        keep_work_dir: args.work.is_some(),
        ffmpeg: args.ffmpeg.clone(),
        video,
        audio,
        structure: args.structure()?,
        exclude_tracks: args.exclude_tracks.iter().cloned().collect(),
        jobs: args.jobs.max(1),
    };
    let printer = EventPrinter::start();
    let events = EventSender::new(printer.sender());
    let result = PackJob::new(options).run(&events, &cancel);
    drop(events);
    printer.finish();
    let summary = match result {
        Err(TranscodeError::Cancelled) => {
            anyhow::bail!("cancelled; rerun the same command to resume")
        }
        other => other?,
    };
    println!(
        "packed {} ({:.1} MB, {:.3} s): {} cells, {} chapters, {} audio and {} subtitle tracks",
        summary.output.display(),
        summary.size_bytes as f64 / 1e6,
        summary.duration_seconds,
        summary.cells,
        summary.chapters,
        summary.audio_tracks,
        summary.subtitle_tracks
    );
    println!(
        "segments encoded {}, reused {}; trailing silence {:.1} s ({:.2} MB); largest audio join drift {:.1} ms",
        summary.segments_encoded,
        summary.segments_resumed,
        summary.padding_seconds,
        summary.padding_bytes as f64 / 1e6,
        summary.max_join_drift_ms
    );
    Ok(())
}

/// One line per encoder: its name, its label and what the probe found.
fn print_encoders(tools: &FfmpegTools) {
    for codec in VideoCodec::ALL {
        let state = match tools.encoder_probe(codec) {
            Some(p) => match (&p.eight_bit, &p.ten_bit) {
                (Verdict::Usable, Verdict::Usable) => "8-bit, 10-bit".to_owned(),
                (Verdict::Usable, Verdict::Refused(why)) => format!("8-bit only ({why})"),
                (Verdict::Refused(why), _) => format!("not usable: {why}"),
            },
            None => "not probed".to_owned(),
        };
        println!("{:<20} {:<36} {state}", codec.name(), codec.spec().label);
    }
}
