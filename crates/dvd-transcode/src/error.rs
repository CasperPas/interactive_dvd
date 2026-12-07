//! Errors of the transcode pipeline.

use std::io;
use std::path::{Path, PathBuf};

use dvd_core::manifest::StructureError;
use dvd_parser::ParseError;

/// Everything that can stop a pack.
#[derive(Debug, thiserror::Error)]
pub enum TranscodeError {
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    /// ffmpeg/ffprobe missing, too old, or without a needed encoder.
    #[error("{0}")]
    Tools(String),
    /// A subprocess exited with an error.
    #[error("{tool} failed ({status}): {detail}")]
    Process {
        tool: String,
        status: String,
        detail: String,
    },
    /// A subprocess that was still running at its time limit; it was killed.
    #[error("{tool} did not finish within {seconds} s and was stopped")]
    TimedOut { tool: String, seconds: u64 },
    /// ffprobe output that does not have the expected shape.
    #[error("unexpected ffprobe output for {file}: {message}")]
    Probe { file: String, message: String },
    #[error("structure options: {0}")]
    Structure(#[from] StructureError),
    #[error("{0}")]
    Settings(String),
    #[error("extraction found {} consistency problem(s): {}", .0.len(), .0.join("; "))]
    Extraction(Vec<String>),
    /// Measured timestamps that do not match the expected cell layout.
    #[error("measured timeline: {0}")]
    Timeline(String),
    #[error("manifest validation failed: {}", .0.join("; "))]
    Validation(Vec<String>),
    #[error("output check failed: {}", .0.join("; "))]
    Verification(Vec<String>),
    /// The work directory was made for another disc, by an older packer,
    /// or holds unrelated files; it is never wiped silently.
    #[error(
        "the work folder {} was not made for this disc (it belongs to another disc, was made by \
         an older version of the packer, or holds other files); remove that folder or choose \
         another work folder",
        work.display()
    )]
    WorkDirInUse { work: PathBuf },
    #[error("cancelled")]
    Cancelled,
}

/// Result of the transcode pipeline.
pub type Result<T> = std::result::Result<T, TranscodeError>;

/// Maps an I/O error to [`TranscodeError::Io`] naming `path`.
pub(crate) fn io_err(path: &Path) -> impl FnOnce(io::Error) -> TranscodeError + '_ {
    move |source| TranscodeError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Reads and parses a JSON file.
pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = std::fs::read(path).map_err(io_err(path))?;
    serde_json::from_slice(&bytes).map_err(|source| TranscodeError::Json {
        path: path.to_path_buf(),
        source,
    })
}

/// Writes `value` as pretty JSON through a `.part` file and a rename, so a
/// file that exists is always complete.
pub(crate) fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|source| TranscodeError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    write_atomic(path, &bytes)
}

/// Writes `bytes` through a `.part` file and a rename.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let part = part_path(path);
    std::fs::write(&part, bytes).map_err(io_err(&part))?;
    std::fs::rename(&part, path).map_err(io_err(path))
}

/// `<path>.part`.
pub(crate) fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}
