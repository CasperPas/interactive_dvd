//! Keyboard and pointer input mapping.

pub mod keymap;
pub mod pointer;

pub use keymap::{KeyContext, PlayerCommand, command_for_key};
pub use pointer::PointerAction;
