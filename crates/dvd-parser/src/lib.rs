//! Pure-Rust reader for DVD-Video sources.
//!
//! - [`source`]: access to the `VIDEO_TS` files of a folder, ISO 9660 image
//!   or Nero NRG image,
//!   including sector reads across a logical VOB set.
//! - [`ifo`]: parsing of `VIDEO_TS.IFO` and every `VTS_nn_0.IFO` into the typed
//!   [`model`], with automatic fallback to the `.BUP` backups.
//!
//! Input files are treated as untrusted: every read is bounds-checked, table
//! counts are checked against the file size before allocation, and malformed
//! data yields a [`ParseError`] naming the file and byte offset.

pub mod error;
pub mod ifo;
pub mod model;
pub mod source;
pub mod vob;

pub use error::{ParseError, Result};
pub use ifo::parse_disc;
pub use model::Disc;
pub use source::{DvdSource, open};

/// Opens the source at `path` (folder or disc image) and parses it.
pub fn open_and_parse(path: &std::path::Path) -> Result<Disc> {
    let source = open(path)?;
    parse_disc(source.as_ref())
}
