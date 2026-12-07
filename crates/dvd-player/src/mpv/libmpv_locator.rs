//! Finding the libmpv shared library to load.

use std::path::{Path, PathBuf};

/// File name of the libmpv shared library on this platform.
pub const LIBMPV_FILE: &str = if cfg!(windows) {
    "libmpv-2.dll"
} else if cfg!(target_os = "macos") {
    "libmpv.2.dylib"
} else {
    "libmpv.so.2"
};

/// How a development checkout gets libmpv, for the not-found message.
pub const BUILD_HINT: &str = if cfg!(windows) {
    "run tools/fetch-libmpv.ps1 (development)"
} else {
    "run tools/make-lgpl-libmpv.sh (development)"
};

/// Places to look, in order: the explicit path, `IDVD_LIBMPV`, the
/// executable's folder, the packaged library folder next to it (macOS app
/// bundle `Contents/Frameworks`, Linux AppImage `usr/lib`), and
/// (development builds) the repository's `third_party/libmpv/` (and its
/// `lib/` folder on macOS and Linux) filled by the libmpv build tools. On Linux and
/// macOS the bare file name is tried last, so the system loader searches.
pub fn candidates(explicit: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = explicit {
        out.push(p.to_path_buf());
    }
    if let Some(p) = std::env::var_os("IDVD_LIBMPV") {
        out.push(PathBuf::from(p));
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::parent)
    {
        out.push(dir.join(LIBMPV_FILE));
        if cfg!(target_os = "macos") {
            out.push(dir.join("../Frameworks").join(LIBMPV_FILE));
        } else if !cfg!(windows) {
            out.push(dir.join("../lib").join(LIBMPV_FILE));
        }
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/libmpv");
    out.push(repo.join(LIBMPV_FILE));
    if !cfg!(windows) {
        // tools/make-lgpl-libmpv.sh installs into lib/.
        out.push(repo.join("lib").join(LIBMPV_FILE));
    }
    if !cfg!(windows) {
        out.push(PathBuf::from(LIBMPV_FILE));
    }
    out
}

/// The first candidate that exists (bare names are kept for the loader).
pub fn locate(explicit: Option<&Path>) -> Result<PathBuf, Vec<PathBuf>> {
    let all = candidates(explicit);
    all.iter()
        .find(|p| p.is_file() || p.parent().is_none_or(|d| d.as_os_str().is_empty()))
        .cloned()
        .ok_or(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_candidates_include_the_build_script_output_folder() {
        let all = candidates(None);
        if cfg!(not(windows)) {
            let lib_folder = Path::new("third_party")
                .join("libmpv")
                .join("lib")
                .join(LIBMPV_FILE);
            assert!(all.iter().any(|p| p.ends_with(&lib_folder)), "{all:?}");
        }
    }

    #[test]
    fn explicit_path_is_tried_first() {
        let explicit = PathBuf::from("/opt/custom/libmpv-test.dylib");
        assert_eq!(candidates(Some(&explicit))[0], explicit);
    }
}
