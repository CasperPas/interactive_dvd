//! Overlay images on disk and their `overlays.zip`.
//!
//! Images are stored in a staging directory under names derived from
//! their content (`<64-bit FNV-1a hash>.png`), so identical images are kept
//! once, names are stable across runs and resumed runs reuse earlier files.
//! Names are generated here, never taken from disc data.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::stored_zip_writer::StoredZipWriter;

/// Content-addressed PNG store.
#[derive(Debug, Clone)]
pub struct OverlayStore {
    dir: PathBuf,
}

impl OverlayStore {
    /// Uses (and creates) `dir`.
    pub fn open(dir: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
        })
    }

    /// Stores `png` and returns its name; an identical image already stored
    /// returns the existing name.
    pub fn put(&self, png: &[u8]) -> io::Result<String> {
        let hash = fnv1a(png);
        for n in 0u32.. {
            let name = match n {
                0 => format!("{hash:016x}.png"),
                _ => format!("{hash:016x}-{n}.png"),
            };
            let path = self.dir.join(&name);
            match std::fs::read(&path) {
                Ok(existing) if existing == png => return Ok(name),
                Ok(_) => continue, // hash collision with different bytes
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let tmp = self.dir.join(format!("{name}.part"));
                    std::fs::write(&tmp, png)?;
                    std::fs::rename(&tmp, &path)?;
                    return Ok(name);
                }
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("overlay name space exhausted"))
    }

    /// Writes the named images into a stored (uncompressed) zip at `out`,
    /// in name order. Names not produced by [`OverlayStore::put`] are refused.
    pub fn write_zip(&self, names: &BTreeSet<String>, out: &Path) -> io::Result<()> {
        let tmp = out.with_extension("zip.part");
        let mut zip = StoredZipWriter::new(io::BufWriter::new(std::fs::File::create(&tmp)?));
        for name in names {
            if !is_store_name(name) {
                return Err(io::Error::other(format!("not an overlay name: {name}")));
            }
            zip.add(name, &std::fs::read(self.dir.join(name))?)?;
        }
        zip.finish()?.flush()?;
        std::fs::rename(&tmp, out)
    }
}

/// True for names of the form `<16 hex>.png` or `<16 hex>-<n>.png`.
fn is_store_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".png") else {
        return false;
    };
    let (hash, suffix) = stem.split_once('-').unwrap_or((stem, "1"));
    hash.len() == 16
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && !suffix.is_empty()
        && suffix.bytes().all(|b| b.is_ascii_digit())
}

/// 64-bit FNV-1a.
fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}
