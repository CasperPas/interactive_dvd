//! Thin libmpv binding for InterDVD's player.
//!
//! libmpv is loaded at run time from a path the caller chooses
//! ([`MpvLibrary::load`]), so the workspace builds without it and the shared
//! library stays replaceable as its LGPL licence requires. The raw functions
//! come from [`ffi`], generated once by bindgen over libmpv's ISC-licensed
//! headers. This is the only InterDVD crate that uses `unsafe`; everything it
//! exports is safe:
//!
//! - [`Mpv`]: a player core (options, commands, properties, events, wakeup);
//! - [`RenderContext`]: the OpenGL render API drawing into a framebuffer of
//!   the caller's GL context.

mod error;
#[allow(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    unsafe_op_in_unsafe_fn,
    missing_debug_implementations,
    clippy::all,
    clippy::undocumented_unsafe_blocks
)]
pub mod ffi;
mod mpv_event;
mod mpv_handle;
mod mpv_library;
mod mpv_renderer;

pub use error::MpvError;
pub use mpv_event::{EndFileReason, MpvEvent, PropertyKind, PropertyValue};
pub use mpv_handle::Mpv;
pub use mpv_library::MpvLibrary;
pub use mpv_renderer::{ProcAddressFn, RenderContext};
