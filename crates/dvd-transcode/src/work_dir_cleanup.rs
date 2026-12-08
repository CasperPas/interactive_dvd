//! Removes the work directory of a finished pack.
//!
//! Only the subfolders and files the packer itself makes are deleted (the
//! subfolders with everything in them). Anything else beside them stays, and
//! the folder with it. The source record goes last, so a folder that could not be emptied is
//! still recognised as belonging to its disc.

use std::io::ErrorKind;
use std::path::Path;

use crate::error::{Result, io_err};
use crate::job_tracks::MUX_DIR;
use crate::segment_encoder::ENC_DIR;
use crate::source_fingerprint::SOURCE_FINGERPRINT_FILE;

const FOLDERS: [&str; 5] = ["segments", "overlays", ENC_DIR, MUX_DIR, "verify"];
/// The packer's files, then the ones file managers leave in viewed folders.
const FILES: [&str; 6] = [
    "button-sets.json",
    "overlays.zip",
    "sector-map.json",
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
];

/// Deletes the packer's files in `work`, and `work` itself when nothing else
/// is in it. Returns whether the folder is gone.
pub fn remove_work_dir(work: &Path) -> Result<bool> {
    let record = work.join(SOURCE_FINGERPRINT_FILE);
    if !record.is_file() {
        return Ok(false);
    }
    for name in FOLDERS {
        let path = work.join(name);
        ignore_missing(std::fs::remove_dir_all(&path)).map_err(io_err(&path))?;
    }
    for name in FILES {
        let path = work.join(name);
        ignore_missing(std::fs::remove_file(&path)).map_err(io_err(&path))?;
    }
    for entry in std::fs::read_dir(work).map_err(io_err(work))? {
        if entry.map_err(io_err(work))?.file_name() != SOURCE_FINGERPRINT_FILE {
            return Ok(false);
        }
    }
    std::fs::remove_file(&record).map_err(io_err(&record))?;
    std::fs::remove_dir(work).map_err(io_err(work))?;
    Ok(true)
}

fn ignore_missing(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
