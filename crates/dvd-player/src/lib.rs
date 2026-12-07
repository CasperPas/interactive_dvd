//! InterDVD's player: a libmpv-based media player that runs the DVD
//! navigation VM for interactive Matroska files and plays any other file
//! plainly.
//!
//! - [`container`]: Matroska tag check and attachment reading (manifest,
//!   overlays) without touching the media payload.
//! - [`dvd`]: the runtime between the VM ([`dvd_core::vm::Interpreter`]) and
//!   mpv: cell clock and exact stop, track selection, seek limits.
//! - [`mpv`]: the mpv core as this player uses it, and its event pump.
//! - [`overlay`]: video placement in the window and menu button overlays.
//! - [`input`]: key and pointer mapping.
//! - [`script`]: scripted input and live navigation traces (verification).
//! - [`app`], [`session`], [`gl_context`], [`ui`]: the window and its parts
//!   (chromeless title bar, floating controls, backdrop blur, gestures).
//! - [`player_settings`]: the remembered volume.
//!
//! All `unsafe` lives in `dvd-mpv-sys` and in eframe's OpenGL backend.

pub mod app;
mod app_commands;
mod app_input;
mod app_view;
pub mod cli_options;
pub mod container;
pub mod dvd;
pub mod frame_capture;
pub mod frame_stats;
pub mod gl_context;
pub mod input;
pub mod mpv;
pub mod open_requests;
pub mod overlay;
pub mod player_log;
pub mod player_settings;
pub mod script;
pub mod session;
mod session_commands;
pub mod ui;
