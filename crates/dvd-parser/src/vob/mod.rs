//! VOB contents: NAV pack detection and PCI (button) decoding.
//!
//! Everything here works on in-memory packs and returns `None` for data
//! that does not have the expected shape; nothing panics on bad input.

mod nav_pack;
mod pci;

pub use nav_pack::{NavPack, split_nav_pack};
pub use pci::{Highlight, Pci, PciButton, parse_pci};
