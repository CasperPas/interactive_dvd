//! The DVD layer of the player.
//!
//! [`DvdRuntime`] is the single translation point between the navigation VM
//! (`dvd_core::vm::Interpreter`, which never sees mpv) and mpv: it turns VM
//! actions into mpv calls and mpv events into VM events. The other modules
//! are pure helpers it uses.

pub mod cell_clock;
mod runtime;
#[cfg(test)]
mod runtime_lookahead_tests;
mod runtime_menus;
mod runtime_timing;
mod runtime_tracks;
mod runtime_user;
pub mod seek_guard;
pub mod track_selector;

pub use runtime::{DvdRuntime, OverlayState, RuntimeStats, RuntimeStatus};
pub use runtime_menus::{DvdStreamMenus, DvdStreamOption};
