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
