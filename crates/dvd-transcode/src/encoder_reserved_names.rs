//! The options InterDVD writes itself for an encoder: its quality and speed
//! arguments, its advanced options, the device options and the keys it puts
//! in the dictionary options. An extra option may not use one of these
//! (that would duplicate or override a setting the user made in the window).

use std::collections::BTreeMap;

use crate::encode_settings::{Deinterlace, VideoCodec, VideoSettings};
use crate::encoder_option_spec::Target;
use crate::encoder_option_table::options_of;
use crate::encoder_options::PARAM_OPTIONS;
use crate::extra_option_refusals::normalize;

/// What InterDVD writes for one encoder, and what sets each name.
#[derive(Debug, Default)]
pub struct ReservedNames {
    /// Normalized flag names (without the dash) -> what sets them.
    pub flags: BTreeMap<String, String>,
    /// Dictionary option -> normalized keys it holds -> what sets them.
    pub param_keys: BTreeMap<&'static str, BTreeMap<String, String>>,
}

const OWN_ARGUMENTS: &str = "the encoder's own arguments";

impl ReservedNames {
    /// What `codec` writes by itself: the default arguments in both rate
    /// modes, the device options and every advanced option's target.
    pub fn of(codec: VideoCodec) -> Self {
        let mut r = Self::default();
        let quality = VideoSettings {
            codec,
            quality: codec.spec().quality.map_or(0, |q| q.default),
            preset: codec.default_preset().to_owned(),
            ten_bit: false,
            deinterlace: Deinterlace::Off,
            upscale: false,
            advanced: BTreeMap::new(),
        };
        let mut bitrate = quality.clone();
        bitrate.advanced.insert("bitrate".into(), "1000".into());
        for v in [&quality, &bitrate] {
            r.add_arguments(&crate::ffmpeg_command::video_codec_args(v), OWN_ARGUMENTS);
        }
        for flag in codec
            .spec()
            .device_args
            .iter()
            .filter(|a| a.starts_with('-'))
        {
            r.flags.insert(
                normalize(flag.trim_start_matches('-')),
                "the device options".into(),
            );
        }
        for option in options_of(codec) {
            let by = format!("the {} option", option.label);
            match option.target {
                Target::Flag(flag) => {
                    r.flags.insert(normalize(flag), by);
                }
                Target::Param { option, key } => {
                    r.param_keys
                        .entry(option)
                        .or_default()
                        .insert(normalize(key), by);
                }
                Target::Bitrate => {
                    r.flags.insert("b".into(), by);
                }
                Target::MaxRate => {
                    r.flags.insert("maxrate".into(), by.clone());
                    r.flags.insert("bufsize".into(), by);
                }
                Target::KeyframeSeconds => {
                    r.flags.insert("g".into(), by);
                }
            }
        }
        r
    }

    /// Records the flags and dictionary keys of an argument list.
    fn add_arguments(&mut self, args: &[String], by: &str) {
        for (i, arg) in args.iter().enumerate() {
            let Some(name) = arg.strip_prefix('-') else {
                continue;
            };
            if let Some(option) = PARAM_OPTIONS.iter().find(|o| **o == name) {
                let value = args.get(i + 1).map_or("", String::as_str);
                for (key, _) in value.split(':').filter_map(|piece| piece.split_once('=')) {
                    self.param_keys
                        .entry(option)
                        .or_default()
                        .insert(normalize(key), by.to_owned());
                }
            } else {
                self.flags.insert(normalize(name), by.to_owned());
            }
        }
    }
}
