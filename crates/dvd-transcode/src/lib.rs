//! InterDVD transcode pipeline: from a DVD-Video source to one interactive
//! Matroska file.
//!
//! - [`extract`]: VOB walking into a work directory (segments, button sets,
//!   overlay images, VobSub pairs, sector map).
//! - [`FfmpegTools`]: ffmpeg/ffprobe discovery and capability checks;
//!   [`VideoSettings`], [`AudioSettings`] and [`Preset`]s.
//! - Per segment encode with forced keyframes at cell starts, measurement
//!   with ffprobe, the timeline of the joined video, audio tracks padded
//!   with silence, VobSub tracks, chapters, and the single-call final mux.
//! - Per-track options ([`track_options`]: tracks left out, per-track
//!   audio codec), the disc's [`track_catalog`] and the early
//!   [`check_structure`] for front ends.
//! - [`PackJob`]: the whole pipeline with typed [`PackEvent`]s, resume and
//!   [`CancelToken`]; [`rebuild_manifest`] derives `manifest.json` again
//!   from the `ifo.zip` and `sector-map.json` attachments.
//!
//! ffmpeg is a separate program run as a subprocess with argument vectors:
//! the copy bundled beside the packer, or one the user chose, or one on
//! `PATH`. No name taken from the disc is used as a file name.

pub mod audio_track_plan;
mod bundled_ffmpeg;
pub mod chapters;
pub mod encode_presets;
pub mod encode_settings;
pub mod encoder_arguments;
pub mod encoder_catalog;
pub mod encoder_option_spec;
pub mod encoder_option_table;
pub mod encoder_options;
pub mod encoder_param_allow_list;
pub mod encoder_probe;
mod encoder_reserved_names;
mod encoder_table_hardware;
mod encoder_table_software;
mod encoder_verdict;
mod error;
pub mod extra_encoder_options;
mod extra_option_refusals;
pub mod extract;
pub mod ffmpeg_command;
pub mod ffmpeg_locator;
mod ffmpeg_path_search;
pub mod ffmpeg_process;
pub mod frame_geometry;
pub mod ifo_archive;
mod job;
mod job_events;
mod job_manifest;
mod job_options;
mod job_segments;
mod job_tracks;
pub mod matroska_mux;
pub mod matroska_tracks;
pub mod pack_record;
mod parallel_work;
pub mod progress_parser;
pub mod segment_encoder;
mod segment_measure;
pub mod silence_padding;
pub mod source_fingerprint;
pub mod structure_check;
pub mod timeline_builder;
pub mod timestamp_probe;
pub mod tool_command;
pub mod track_catalog;
pub mod track_labels;
pub mod track_options;
pub mod track_readback;
pub mod verify_output;
pub mod vobsub_pair;
pub mod work_dir_cleanup;

pub use encode_presets::{Preset, check_settings, check_settings_probed};
pub use encode_settings::{AudioCodec, AudioSettings, Deinterlace, VideoCodec, VideoSettings};
pub use encoder_probe::{PROBE_TIMEOUT, SETTINGS_PROBE_TIMEOUT};
pub use encoder_verdict::{EncoderProbe, Verdict};
pub use error::{Result, TranscodeError};
pub use ffmpeg_locator::{FfmpegTools, ToolSource};
pub use job::PackJob;
pub use job_events::{CancelToken, EventSender, PackEvent, PackStage};
pub use job_options::{PackOptions, PackSummary, default_work_dir};
pub use pack_record::{PackRecord, rebuild_manifest};
pub use structure_check::{StructureCheck, check_structure};
pub use track_catalog::{CatalogTrack, track_catalog};
