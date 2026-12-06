//! The DVD-Video virtual machine: command decoding and the interpreter.
//!
//! This module never touches parser types or I/O: it runs on a
//! [`Manifest`](crate::manifest::Manifest) only, so the same code serves the
//! packer CLI (traces) and the player.

mod button_handling;
mod command_ast;
mod command_ast_instructions;
mod command_decode;
mod command_decode_instructions;
mod command_display;
mod command_display_instructions;
mod command_exec;
mod events;
mod interpreter;
mod link_processing;
mod pgc_playback;
mod program_sequencing;
pub mod registers;
mod state;
mod stream_selection;
mod system_space_jumps;
pub mod user_operations;
mod vm_command;

pub use command_ast::*;
pub use command_decode::decode;
pub use events::{Action, Direction, Event, MenuKind, StillTime, StreamSelection};
pub use interpreter::Interpreter;
pub use registers::Registers;
pub use state::{Domain, Location, Playback, RandomPrograms, ResumeInfo, Rng, VmState};
pub use vm_command::VmCommand;
