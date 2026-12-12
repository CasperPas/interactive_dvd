//! Shared test helpers: fixture disc bytes, an in-memory source, a scratch
//! directory writer and an ISO 9660 image builder.

#![allow(dead_code)]

pub mod domain_input_builder;
pub mod fixture_disc;
pub mod ifo_fixture_builder;
pub mod iso_image_builder;
pub mod nrg_image_builder;
pub mod vob_pack_builder;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dvd_parser::error::{ParseError, Result};
use dvd_parser::source::DvdSource;

/// A source whose files live in memory, for feeding edited IFO bytes.
#[derive(Debug, Clone)]
pub struct MemorySource(pub BTreeMap<String, Vec<u8>>);

impl DvdSource for MemorySource {
    fn list_files(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }

    fn file_size(&self, name: &str) -> Result<u64> {
        self.file(name).map(|f| f.len() as u64)
    }

    fn read_at(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()> {
        let data = self.file(name)?;
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        let slice = start
            .checked_add(buf.len())
            .and_then(|end| data.get(start..end))
            .ok_or_else(|| ParseError::OutOfBounds {
                file: name.to_owned(),
                offset,
                len: buf.len() as u64,
                size: data.len() as u64,
            })?;
        buf.copy_from_slice(slice);
        Ok(())
    }
}

impl MemorySource {
    fn file(&self, name: &str) -> Result<&Vec<u8>> {
        self.0
            .get(&name.to_ascii_uppercase())
            .ok_or_else(|| ParseError::FileNotFound {
                file: name.to_owned(),
            })
    }
}

/// A scratch directory under the system temp dir, removed on drop.
#[derive(Debug)]
pub struct ScratchDir(pub PathBuf);

impl ScratchDir {
    /// Creates `<temp>/idvd-test-<name>-<pid>`, replacing any leftover.
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("idvd-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create scratch dir");
        ScratchDir(path)
    }

    /// Writes `files` into `<scratch>/<dir_name>/` and returns that directory.
    pub fn write_files(&self, dir_name: &str, files: &BTreeMap<String, Vec<u8>>) -> PathBuf {
        let dir = self.0.join(dir_name);
        std::fs::create_dir_all(&dir).expect("create dir");
        for (name, bytes) in files {
            std::fs::write(dir.join(name), bytes).expect("write fixture file");
        }
        dir
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
