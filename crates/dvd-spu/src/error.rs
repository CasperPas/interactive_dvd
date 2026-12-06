//! Errors of subpicture decoding and image output.

/// Why a subpicture unit could not be decoded or an image not written.
#[derive(Debug, thiserror::Error)]
pub enum SpuError {
    /// A read at this byte offset ran past the end of the unit.
    #[error("subpicture unit truncated at byte {0}")]
    Truncated(usize),
    /// The control sequences never set this attribute.
    #[error("subpicture unit has no {0}")]
    Missing(&'static str),
    #[error("PNG encoding failed: {0}")]
    Png(#[from] png::EncodingError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
