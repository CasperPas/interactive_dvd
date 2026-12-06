//! `ifo.zip`: the disc's IFO files, untouched, so a later packer or player
//! can parse the navigation again. Written as a stored zip; read back with
//! a minimal reader of stored entries and served to the IFO parser through
//! an in-memory [`DvdSource`].

use std::collections::BTreeMap;
use std::io::{BufWriter, Write};
use std::path::Path;

use dvd_parser::error::ParseError;
use dvd_parser::source::DvdSource;
use dvd_spu::StoredZipWriter;

use crate::error::{Result, io_err, part_path};

const CENTRAL_HEADER: u32 = 0x0201_4B50;
const END_OF_CENTRAL_DIR: u32 = 0x0605_4B50;
const LOCAL_HEADER_LEN: usize = 30;

/// Names stored: `VIDEO_TS.IFO` and every `VTS_nn_0.IFO`; a missing IFO is
/// replaced by its `.BUP` copy (the parser falls back to it the same way).
pub fn ifo_names(source: &dyn DvdSource, title_sets: u8) -> Vec<String> {
    std::iter::once("VIDEO_TS".to_owned())
        .chain((1..=title_sets).map(|n| format!("VTS_{n:02}_0")))
        .filter_map(|stem| {
            [format!("{stem}.IFO"), format!("{stem}.BUP")]
                .into_iter()
                .find(|name| source.has_file(name))
        })
        .collect()
}

/// Writes the IFOs of `source` into `out` (stored entries, name order).
pub fn write_ifo_zip(source: &dyn DvdSource, title_sets: u8, out: &Path) -> Result<()> {
    let part = part_path(out);
    let file = std::fs::File::create(&part).map_err(io_err(&part))?;
    let mut zip = StoredZipWriter::new(BufWriter::new(file));
    for name in ifo_names(source, title_sets) {
        let bytes = source.read_file(&name)?;
        zip.add(&name, &bytes).map_err(io_err(&part))?;
    }
    zip.finish()
        .and_then(|mut w| w.flush())
        .map_err(io_err(&part))?;
    std::fs::rename(&part, out).map_err(io_err(out))
}

/// Entries of a stored (uncompressed) zip; `None` when it is not one.
pub fn read_stored_zip(bytes: &[u8]) -> Option<BTreeMap<String, Vec<u8>>> {
    let u16_at = |o: usize| Some(u16::from_le_bytes(bytes.get(o..o + 2)?.try_into().ok()?));
    let u32_at = |o: usize| Some(u32::from_le_bytes(bytes.get(o..o + 4)?.try_into().ok()?));
    let eocd = (0..=bytes.len().checked_sub(22)?)
        .rev()
        .find(|&o| u32_at(o) == Some(END_OF_CENTRAL_DIR))?;
    let count = usize::from(u16_at(eocd + 10)?);
    let mut at = usize::try_from(u32_at(eocd + 16)?).ok()?;
    let mut out = BTreeMap::new();
    for _ in 0..count {
        if u32_at(at)? != CENTRAL_HEADER || u16_at(at + 10)? != 0 {
            return None; // not a central header, or not stored
        }
        let size = usize::try_from(u32_at(at + 20)?).ok()?;
        let name_len = usize::from(u16_at(at + 28)?);
        let extra_len = usize::from(u16_at(at + 30)?);
        let comment_len = usize::from(u16_at(at + 32)?);
        let local = usize::try_from(u32_at(at + 42)?).ok()?;
        let name = String::from_utf8(bytes.get(at + 46..at + 46 + name_len)?.to_vec()).ok()?;
        let data_at = local
            + LOCAL_HEADER_LEN
            + usize::from(u16_at(local + 26)?)
            + usize::from(u16_at(local + 28)?);
        out.insert(name, bytes.get(data_at..data_at + size)?.to_vec());
        at += 46 + name_len + extra_len + comment_len;
    }
    Some(out)
}

/// IFO files held in memory, as a source for [`dvd_parser::parse_disc`].
#[derive(Debug, Clone)]
pub struct MemoryIfoSource {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemoryIfoSource {
    pub fn new(files: BTreeMap<String, Vec<u8>>) -> Self {
        let files = files
            .into_iter()
            .map(|(k, v)| (k.to_ascii_uppercase(), v))
            .collect();
        Self { files }
    }

    fn get(&self, name: &str) -> dvd_parser::Result<&Vec<u8>> {
        self.files
            .get(&name.to_ascii_uppercase())
            .ok_or_else(|| ParseError::invalid(name, 0, "not in ifo.zip"))
    }
}

impl DvdSource for MemoryIfoSource {
    fn list_files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    fn file_size(&self, name: &str) -> dvd_parser::Result<u64> {
        Ok(self.get(name)?.len() as u64)
    }

    fn read_at(&self, name: &str, offset: u64, buf: &mut [u8]) -> dvd_parser::Result<()> {
        let data = self.get(name)?;
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        let src = start
            .checked_add(buf.len())
            .and_then(|end| data.get(start..end))
            .ok_or_else(|| ParseError::invalid(name, offset, "read past the end"))?;
        buf.copy_from_slice(src);
        Ok(())
    }
}
