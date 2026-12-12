//! Error type shared by the source readers and the IFO parser.
//!
//! Every variant that comes from file contents names the file and the byte
//! offset where the problem was found, so a malformed disc can be diagnosed
//! from the message alone.

use std::path::PathBuf;

/// Result alias used across the crate.
pub type Result<T> = std::result::Result<T, ParseError>;

/// Errors raised while opening a DVD source or parsing its IFO files.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// An operating-system level I/O failure while reading `file`.
    #[error("{file}: I/O error: {source}")]
    Io {
        file: String,
        #[source]
        source: std::io::Error,
    },

    /// A read of `len` bytes at `offset` would run past the end of `file`.
    #[error("{file}: read of {len} bytes at offset {offset:#x} runs past end ({size} bytes)")]
    OutOfBounds {
        file: String,
        offset: u64,
        len: u64,
        size: u64,
    },

    /// The bytes at `offset` in `file` do not form a valid structure.
    #[error("{file}: invalid data at offset {offset:#x}: {reason}")]
    Invalid {
        file: String,
        offset: u64,
        reason: String,
    },

    /// The named file does not exist in the source's `VIDEO_TS` directory.
    #[error("{file}: not found in VIDEO_TS")]
    FileNotFound { file: String },

    /// Neither the `.IFO` nor its `.BUP` backup could be parsed.
    #[error("{file} unusable ({primary}); backup failed too ({backup_error})")]
    BackupAlsoFailed {
        file: String,
        primary: Box<ParseError>,
        backup_error: Box<ParseError>,
    },

    /// The image carries only a UDF file system, without an ISO 9660 bridge.
    #[error(
        "{path}: UDF-only image (no ISO 9660 volume descriptor); UDF-only images are not supported"
    )]
    UdfOnlyImage { path: PathBuf },

    /// The path is neither a `VIDEO_TS` folder nor an ISO 9660/Nero NRG image of one.
    #[error("{path}: not a DVD-Video source ({reason})")]
    NotDvdSource { path: PathBuf, reason: String },
}

impl ParseError {
    /// Builds an [`ParseError::Invalid`] for `file` at `offset`.
    pub fn invalid(file: &str, offset: u64, reason: impl Into<String>) -> Self {
        ParseError::Invalid {
            file: file.to_owned(),
            offset,
            reason: reason.into(),
        }
    }

    /// Wraps an I/O error with the name of the file being read.
    pub fn io(file: &str, source: std::io::Error) -> Self {
        ParseError::Io {
            file: file.to_owned(),
            source,
        }
    }
}
