//! Loading the libmpv shared library and checking it before use.

use std::ffi::CStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::error::MpvError;
use crate::ffi;

/// A loaded libmpv shared library (for example `libmpv-2.dll`).
pub struct MpvLibrary {
    raw: ffi::MpvLibrary,
    path: PathBuf,
}

impl fmt::Debug for MpvLibrary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MpvLibrary")
            .field("path", &self.path)
            .finish()
    }
}

/// Checks that every function this crate calls was found; the generated
/// wrappers panic on a missing symbol, so this runs once at load instead.
macro_rules! require_symbols {
    ($raw:expr, $path:expr, [$($name:ident),* $(,)?]) => {
        $(
            if $raw.$name.is_err() {
                return Err(MpvError::MissingSymbol {
                    path: $path.to_path_buf(),
                    symbol: stringify!($name),
                });
            }
        )*
    };
}

impl MpvLibrary {
    /// Loads libmpv from `path` and checks its symbols and client API version.
    pub fn load(path: &Path) -> Result<Arc<Self>, MpvError> {
        // SAFETY: loading a library runs its initialisers. The caller names a
        // libmpv build; libmpv's initialisers only set up its own globals.
        let raw = unsafe { ffi::MpvLibrary::new(path) }.map_err(|source| MpvError::Load {
            path: path.to_path_buf(),
            source,
        })?;
        require_symbols!(
            raw,
            path,
            [
                mpv_client_api_version,
                mpv_error_string,
                mpv_free,
                mpv_create,
                mpv_initialize,
                mpv_terminate_destroy,
                mpv_set_option_string,
                mpv_command,
                mpv_set_property,
                mpv_set_property_string,
                mpv_get_property,
                mpv_observe_property,
                mpv_request_log_messages,
                mpv_wait_event,
                mpv_set_wakeup_callback,
                mpv_render_context_create,
                mpv_render_context_set_update_callback,
                mpv_render_context_update,
                mpv_render_context_render,
                mpv_render_context_report_swap,
                mpv_render_context_free,
            ]
        );
        let library = Self {
            raw,
            path: path.to_path_buf(),
        };
        let (major, minor) = library.api_version();
        if major != 2 {
            return Err(MpvError::ApiVersion { major, minor });
        }
        Ok(Arc::new(library))
    }

    /// Client API version `(major, minor)` of the loaded library.
    pub fn api_version(&self) -> (u32, u32) {
        // SAFETY: the symbol was checked at load; the function takes no
        // arguments and only returns a constant.
        // `c_ulong` is 64-bit on macOS and Linux and 32-bit on Windows: the
        // widening is needed there and redundant elsewhere.
        #[allow(clippy::useless_conversion)]
        let v = u64::from(unsafe { self.raw.mpv_client_api_version() });
        ((v >> 16) as u32, (v & 0xffff) as u32)
    }

    /// Where the library was loaded from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn raw(&self) -> &ffi::MpvLibrary {
        &self.raw
    }

    /// mpv's text for an error code.
    pub(crate) fn error_string(&self, code: i32) -> String {
        // SAFETY: mpv_error_string accepts any value and returns a pointer to
        // a static NUL-terminated string (never NULL).
        let text = unsafe { CStr::from_ptr(self.raw.mpv_error_string(code)) };
        text.to_string_lossy().into_owned()
    }

    /// Turns a negative mpv return code into an error.
    pub(crate) fn check(
        &self,
        code: i32,
        context: impl FnOnce() -> String,
    ) -> Result<(), MpvError> {
        if code >= 0 {
            Ok(())
        } else {
            Err(MpvError::Api {
                context: context(),
                code,
                message: self.error_string(code),
            })
        }
    }
}
