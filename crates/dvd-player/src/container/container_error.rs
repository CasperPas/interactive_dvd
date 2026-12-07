//! Errors while reading a file's container metadata.

use thiserror::Error;

/// Why interactive data could not be read; the file then plays plainly.
#[derive(Debug, Error)]
pub enum ContainerError {
    #[error("cannot read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("malformed Matroska data: {0}")]
    Malformed(String),
    #[error("{what} is {size} bytes, over the {cap}-byte limit")]
    TooLarge { what: String, size: u64, cap: u64 },
    #[error("attachment {0} is missing")]
    MissingAttachment(&'static str),
    #[error("overlay archive: {0}")]
    Zip(String),
    #[error("overlay image {name}: {message}")]
    Image { name: String, message: String },
    #[error("manifest.json is not a valid manifest: {0}")]
    Manifest(#[from] serde_json::Error),
    /// The manifest contradicts itself or the file; every problem found.
    #[error("manifest.json has {} problem(s)", .0.len())]
    InvalidManifest(Vec<String>),
}

impl ContainerError {
    pub(crate) fn malformed(message: impl Into<String>) -> Self {
        Self::Malformed(message.into())
    }

    pub(crate) fn check_size(what: &str, size: u64, cap: u64) -> Result<(), Self> {
        if size > cap {
            return Err(Self::TooLarge {
                what: what.to_owned(),
                size,
                cap,
            });
        }
        Ok(())
    }
}
