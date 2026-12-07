//! `dvd-packer-gui`: a single-window front end over the same
//! [`dvd_transcode::PackJob`] the CLI runs. The window only gathers
//! choices and shows progress; parsing, probing and packing run on worker
//! threads and report over a channel.

pub mod advanced_choices;
pub mod app;
pub mod app_state;
mod app_state_updates;
pub mod automation;
mod automation_log;
pub mod automation_script;
pub mod disc_summary;
pub mod first_play_choices;
pub mod loaded_data;
mod panels;
pub mod progress_model;
mod screenshot;
pub mod settings_mapping;
pub mod settings_store;
pub mod structure_tree;
pub mod user_messages;
pub mod worker;
