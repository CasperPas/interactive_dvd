//! A `VIDEO_TS` directory on the local file system.
//!
//! File names are matched case-insensitively, since discs copied on
//! case-sensitive systems often end up as `video_ts/vts_01_0.ifo`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::DvdSource;
use crate::error::{ParseError, Result};

/// Name of the directory that holds the DVD-Video files.
const VIDEO_TS: &str = "VIDEO_TS";

/// A DVD source backed by a `VIDEO_TS` directory.
#[derive(Debug, Clone)]
pub struct FolderSource {
    /// Upper-case file name to its real path on disk.
    files: BTreeMap<String, PathBuf>,
}

impl FolderSource {
    /// Opens `path`, which is either the `VIDEO_TS` directory itself or a
    /// directory that contains one (matched case-insensitively).
    pub fn open(path: &Path) -> Result<Self> {
        let dir = if contains_video_manager(path)? {
            path.to_path_buf()
        } else {
            find_child_dir(path, VIDEO_TS)?.ok_or_else(|| ParseError::NotDvdSource {
                path: path.to_path_buf(),
                reason: "no VIDEO_TS.IFO here and no VIDEO_TS sub-directory".to_owned(),
            })?
        };
        let mut files = BTreeMap::new();
        for entry in read_dir(&dir)? {
            if entry.1.is_file() {
                files.insert(entry.0.to_ascii_uppercase(), entry.1);
            }
        }
        Ok(Self { files })
    }

    fn path_of(&self, name: &str) -> Result<&PathBuf> {
        self.files
            .get(&name.to_ascii_uppercase())
            .ok_or_else(|| ParseError::FileNotFound {
                file: name.to_owned(),
            })
    }
}

impl DvdSource for FolderSource {
    fn list_files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    fn file_size(&self, name: &str) -> Result<u64> {
        let path = self.path_of(name)?;
        std::fs::metadata(path)
            .map(|m| m.len())
            .map_err(|e| ParseError::io(name, e))
    }

    fn read_at(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()> {
        let size = self.file_size(name)?;
        let end = offset.checked_add(buf.len() as u64);
        if end.is_none_or(|end| end > size) {
            return Err(ParseError::OutOfBounds {
                file: name.to_owned(),
                offset,
                len: buf.len() as u64,
                size,
            });
        }
        let mut file = File::open(self.path_of(name)?).map_err(|e| ParseError::io(name, e))?;
        file.seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(buf))
            .map_err(|e| ParseError::io(name, e))
    }
}

/// True when `dir` holds `VIDEO_TS.IFO` or `VIDEO_TS.BUP` (any case).
fn contains_video_manager(dir: &Path) -> Result<bool> {
    Ok(read_dir(dir)?.iter().any(|(name, path)| {
        let upper = name.to_ascii_uppercase();
        (upper == "VIDEO_TS.IFO" || upper == "VIDEO_TS.BUP") && path.is_file()
    }))
}

/// Finds a sub-directory of `dir` named `wanted`, ignoring case.
fn find_child_dir(dir: &Path, wanted: &str) -> Result<Option<PathBuf>> {
    Ok(read_dir(dir)?
        .into_iter()
        .find(|(name, path)| name.eq_ignore_ascii_case(wanted) && path.is_dir())
        .map(|(_, path)| path))
}

/// Lists `(file name, path)` pairs of `dir`, skipping names that are not UTF-8.
fn read_dir(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let label = dir.display().to_string();
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| ParseError::io(&label, e))? {
        let entry = entry.map_err(|e| ParseError::io(&label, e))?;
        if let Ok(name) = entry.file_name().into_string() {
            out.push((name, entry.path()));
        }
    }
    Ok(out)
}
