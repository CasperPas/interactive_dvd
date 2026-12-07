//! Every advanced option's ffmpeg name is one the real ffmpeg lists for its
//! encoder (or a generic option ffmpeg accepts for all). Runs only when
//! `IDVD_FFMPEG` names an ffmpeg binary or folder; otherwise it is skipped.

use std::path::Path;

use dvd_transcode::encoder_option_spec::Target;
use dvd_transcode::encoder_option_table::options_of;
use dvd_transcode::{FfmpegTools, VideoCodec};

#[test]
fn managed_option_names_exist_in_the_real_ffmpeg() {
    let Some(path) = std::env::var_os("IDVD_FFMPEG") else {
        eprintln!("IDVD_FFMPEG is not set; skipped");
        return;
    };
    let mut tools = FfmpegTools::locate(Some(Path::new(&path))).expect("ffmpeg locates");
    let mut checked = 0;
    for codec in VideoCodec::ALL {
        if !tools.encoders.contains(codec.encoder()) || options_of(codec).is_empty() {
            continue;
        }
        tools
            .read_encoder_options(codec)
            .expect("encoder help reads");
        let listed: Vec<String> = tools
            .encoder_option_names(codec)
            .expect("names read")
            .iter()
            .map(|n| n.replace('-', "_"))
            .collect();
        for option in options_of(codec) {
            let name = match option.target {
                Target::Flag(flag) => flag,
                Target::Param { option, .. } => option,
                Target::Bitrate | Target::MaxRate | Target::KeyframeSeconds => continue,
            };
            let generic = ["bf", "refs", "threads"].contains(&name);
            let norm = name.split(':').next().unwrap_or(name).replace('-', "_");
            assert!(
                generic || listed.contains(&norm),
                "{}: option {} writes -{name}, which ffmpeg -h encoder={} does not list",
                codec.name(),
                option.id,
                codec.encoder()
            );
            checked += 1;
        }
    }
    eprintln!(
        "{checked} option names checked against ffmpeg {}",
        tools.version
    );
}

/// Messages with which the encoders' wrappers report a dictionary key they
/// did not take. ffmpeg itself still exits 0 for these, so the text decides.
const REJECTED_KEY_MESSAGES: [&str; 5] = [
    "Error parsing option",
    "Error setting option",
    "Unknown option",
    "Invalid value",
    "Error applying encoder options",
];

#[test]
fn allowed_dictionary_keys_are_accepted_by_the_real_ffmpeg() {
    use dvd_transcode::encoder_param_allow_list::allowed_dictionary;
    use dvd_transcode::tool_command::tool_command;
    use std::process::Stdio;

    let Some(path) = std::env::var_os("IDVD_FFMPEG") else {
        eprintln!("IDVD_FFMPEG is not set; skipped");
        return;
    };
    let tools = FfmpegTools::locate(Some(Path::new(&path))).expect("ffmpeg locates");
    let mut checked = 0;
    for codec in [VideoCodec::SvtAv1, VideoCodec::X265, VideoCodec::X264] {
        let Some((option, keys)) = allowed_dictionary(codec) else {
            continue;
        };
        if !tools.encoders.contains(codec.encoder()) {
            eprintln!(
                "{} is not in this ffmpeg; its keys are not checked",
                codec.encoder()
            );
            continue;
        }
        // The SVT-AV1 keys are pinned to the SVT-AV1 that FFmpeg 9.1 bundles; other builds ship other versions.
        if codec == VideoCodec::SvtAv1 && !tools.version.starts_with("9.") {
            eprintln!(
                "SVT-AV1 keys are checked against FFmpeg 9.x only (this is {})",
                tools.version
            );
            continue;
        }
        for (key, sample) in keys {
            let value = format!("{key}={sample}");
            let out = tool_command(&tools.ffmpeg)
                .args([
                    "-hide_banner",
                    "-nostdin",
                    "-v",
                    "warning",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=320x240:rate=25:duration=0.4",
                    "-c:v",
                    codec.encoder(),
                    &format!("-{option}"),
                    &value,
                    "-f",
                    "null",
                    "-",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .output()
                .expect("ffmpeg runs");
            let log = String::from_utf8_lossy(&out.stderr);
            assert!(
                out.status.success(),
                "{option}={value}: exit {:?}\n{log}",
                out.status
            );
            assert!(
                !REJECTED_KEY_MESSAGES.iter().any(|m| log.contains(m)),
                "{option}={value} is not taken by ffmpeg {}:\n{log}",
                tools.version
            );
            checked += 1;
        }
    }
    eprintln!(
        "{checked} allowed dictionary keys checked against ffmpeg {}",
        tools.version
    );
}
