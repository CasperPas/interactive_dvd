//! InterDVD core: the interactive manifest, the DVD navigation VM and its
//! trace format.
//!
//! - [`manifest`]: manifest types (format 1.1) and [`manifest::build_navigation`],
//!   which derives the navigation part from a parsed disc.
//! - [`vm`]: total decoder of 8-byte commands, disassembler, and the pure,
//!   event-driven [`vm::Interpreter`].
//! - [`trace`]: JSONL navigation traces, the scenario format and its runner,
//!   used to compare this VM with a libdvdnav-based oracle.

pub mod manifest;
pub mod trace;
pub mod vm;
