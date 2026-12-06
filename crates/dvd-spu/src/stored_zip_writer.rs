//! Minimal writer for zip archives whose entries are stored, not deflated
//! (PNG data is already compressed). No zip64: archives and entries stay
//! below 4 GiB and 65 535 entries, or writing fails.

use std::io::{self, Write};

const LOCAL_HEADER: u32 = 0x0403_4B50;
const CENTRAL_HEADER: u32 = 0x0201_4B50;
const END_OF_CENTRAL_DIR: u32 = 0x0605_4B50;
/// Version 2.0 (needed for stored entries with directories).
const VERSION: u16 = 20;
/// 1980-01-01, the earliest DOS date; entries carry no real time.
const DOS_DATE: u16 = 0x0021;

struct CentralEntry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
}

/// Streams entries to `out`, keeping only the central directory in memory.
pub struct StoredZipWriter<W: Write> {
    out: W,
    offset: u64,
    entries: Vec<CentralEntry>,
}

impl<W: Write> std::fmt::Debug for StoredZipWriter<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredZipWriter")
            .field("offset", &self.offset)
            .field("entries", &self.entries.len())
            .finish()
    }
}

fn too_big() -> io::Error {
    io::Error::other("zip archive exceeds the 4 GiB / 65535-entry limit (no zip64)")
}

impl<W: Write> StoredZipWriter<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            offset: 0,
            entries: Vec::new(),
        }
    }

    /// Appends one stored entry.
    pub fn add(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let offset = u32::try_from(self.offset).map_err(|_| too_big())?;
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        let name_len = u16::try_from(name.len()).map_err(|_| too_big())?;
        if self.entries.len() >= usize::from(u16::MAX) {
            return Err(too_big());
        }
        let crc = crc32fast::hash(data);
        let mut header = Vec::with_capacity(30 + name.len());
        header.extend(LOCAL_HEADER.to_le_bytes());
        for v in [VERSION, 0, 0, 0, DOS_DATE] {
            header.extend(v.to_le_bytes()); // version, flags, method, time, date
        }
        for v in [crc, size, size] {
            header.extend(v.to_le_bytes());
        }
        header.extend(name_len.to_le_bytes());
        header.extend(0u16.to_le_bytes());
        header.extend(name.as_bytes());
        self.out.write_all(&header)?;
        self.out.write_all(data)?;
        self.offset += (header.len() + data.len()) as u64;
        self.entries.push(CentralEntry {
            name: name.to_owned(),
            crc,
            size,
            offset,
        });
        Ok(())
    }

    /// Writes the central directory and returns the underlying writer.
    pub fn finish(mut self) -> io::Result<W> {
        let start = u32::try_from(self.offset).map_err(|_| too_big())?;
        let mut dir = Vec::new();
        for e in &self.entries {
            dir.extend(CENTRAL_HEADER.to_le_bytes());
            for v in [VERSION, VERSION, 0, 0, 0, DOS_DATE] {
                dir.extend(v.to_le_bytes()); // made by, needed, flags, method, time, date
            }
            for v in [e.crc, e.size, e.size] {
                dir.extend(v.to_le_bytes());
            }
            for v in [e.name.len() as u16, 0, 0, 0, 0] {
                dir.extend(v.to_le_bytes()); // name, extra, comment, disk, internal attrs
            }
            dir.extend(0u32.to_le_bytes()); // external attributes
            dir.extend(e.offset.to_le_bytes());
            dir.extend(e.name.as_bytes());
        }
        let count = self.entries.len() as u16;
        let size = u32::try_from(dir.len()).map_err(|_| too_big())?;
        start.checked_add(size).ok_or_else(too_big)?;
        dir.extend(END_OF_CENTRAL_DIR.to_le_bytes());
        for v in [0u16, 0, count, count] {
            dir.extend(v.to_le_bytes());
        }
        dir.extend(size.to_le_bytes());
        dir.extend(start.to_le_bytes());
        dir.extend(0u16.to_le_bytes());
        self.out.write_all(&dir)?;
        Ok(self.out)
    }
}
