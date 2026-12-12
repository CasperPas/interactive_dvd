//! Access to the files of a DVD-Video source, whatever its container.
//!
//! A [`DvdSource`] exposes the `VIDEO_TS` directory of a disc: its file list,
//! byte-level reads of single files, and sector reads across a logical VOB
//! set. [`open`] picks the backend from the path: a directory becomes a
//! [`FolderSource`], a regular file is read as an ISO 9660 image, or — when
//! its footer says so — as a Nero NRG image whose data track is presented
//! to the ISO backend as a virtual image.

mod folder_source;
mod iso9660_directory;
mod iso9660_source;
mod nrg_chunks;
mod nrg_reader;
mod nrg_source;
mod vob_set;

use std::fs::File;
use std::path::Path;

pub use folder_source::FolderSource;
pub use iso9660_source::Iso9660Source;
pub use nrg_reader::NrgReader;
pub use vob_set::{VobSet, VobSetKind};

use crate::error::{ParseError, Result};

/// Largest file [`DvdSource::read_file`] loads into memory. IFO files are a
/// few hundred kilobytes at most; anything far larger is not an IFO.
pub const MAX_WHOLE_FILE_READ: u64 = 16 * 1024 * 1024;

/// Read access to the `VIDEO_TS` directory of one disc.
pub trait DvdSource: std::fmt::Debug + Send + Sync {
    /// Upper-case names of the files in `VIDEO_TS`, sorted.
    fn list_files(&self) -> Vec<String>;

    /// Size in bytes of the named file (name matched case-insensitively).
    fn file_size(&self, name: &str) -> Result<u64>;

    /// Fills `buf` from the named file starting at byte `offset`.
    /// Fails if the file is shorter than `offset + buf.len()`.
    fn read_at(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()>;

    /// True when the named file exists.
    fn has_file(&self, name: &str) -> bool {
        let wanted = name.to_ascii_uppercase();
        self.list_files().contains(&wanted)
    }

    /// Reads a whole file, refusing files above [`MAX_WHOLE_FILE_READ`].
    fn read_file(&self, name: &str) -> Result<Vec<u8>> {
        let size = self.file_size(name)?;
        if size > MAX_WHOLE_FILE_READ {
            return Err(ParseError::invalid(
                name,
                0,
                format!("file is {size} bytes, above the {MAX_WHOLE_FILE_READ}-byte limit"),
            ));
        }
        let mut buf = vec![0u8; size as usize];
        self.read_at(name, 0, &mut buf)?;
        Ok(buf)
    }

    /// Reads whole 2048-byte sectors from a logical VOB set, starting at
    /// `first_sector` (relative to the start of the set). `buf.len()` must be
    /// a multiple of the sector size. For repeated reads, build a [`VobSet`]
    /// once and use [`VobSet::read_sectors`].
    fn read_vob_sectors(&self, kind: VobSetKind, first_sector: u32, buf: &mut [u8]) -> Result<()> {
        VobSet::open(self, kind)?.read_sectors(self, first_sector, buf)
    }
}

/// Opens a DVD-Video source: a `VIDEO_TS` folder, a folder containing one,
/// an ISO 9660 image file, or a Nero NRG (DAO) image file. Image files are
/// recognised by content (NRG footer at EOF), never by extension.
pub fn open(path: &Path) -> Result<Box<dyn DvdSource>> {
    let label = path.display().to_string();
    let meta = std::fs::metadata(path).map_err(|e| ParseError::io(&label, e))?;
    if meta.is_dir() {
        return Ok(Box::new(FolderSource::open(path)?));
    }
    let mut file = File::open(path).map_err(|e| ParseError::io(&label, e))?;
    match nrg_chunks::parse(&mut file, &label)? {
        Some(image) => nrg_source::open_matched(path, image),
        None => Ok(Box::new(Iso9660Source::open_file(path)?)),
    }
}
