//! Errors of the libmpv binding.

use std::path::PathBuf;

use thiserror::Error;

/// Anything that can go wrong loading or talking to libmpv.
#[derive(Debug, Error)]
pub enum MpvError {
    #[error("cannot load libmpv from {path}: {source}")]
    Load {
        path: PathBuf,
        source: libloading::Error,
    },
    #[error("libmpv at {path} lacks the function {symbol}")]
    MissingSymbol { path: PathBuf, symbol: &'static str },
    #[error("libmpv client API {major}.{minor} is not supported (need 2.x)")]
    ApiVersion { major: u32, minor: u32 },
    #[error("mpv_create failed (out of memory or broken libmpv)")]
    Create,
    #[error("{context}: {message} (mpv error {code})")]
    Api {
        context: String,
        code: i32,
        message: String,
    },
    #[error("argument contains a NUL byte: {0:?}")]
    Nul(String),
    #[error("a wakeup or update callback is already installed")]
    CallbackSet,
}
