//! Reader for zip archives whose entries are stored (not compressed), as
//! the packer writes `overlays.zip`. Entries are looked up by exact name;
//! each read checks the local header, the stored method and the CRC-32.

use std::collections::HashMap;

use super::container_error::ContainerError;

const END_OF_CENTRAL_DIR: u32 = 0x0605_4B50;
const CENTRAL_HEADER: u32 = 0x0201_4B50;
const LOCAL_HEADER: u32 = 0x0403_4B50;
const MAX_ENTRIES: usize = 65_535;

#[derive(Debug, Clone, Copy)]
struct Entry {
    local_offset: usize,
    size: usize,
    crc: u32,
}

/// An archive held in memory.
#[derive(Debug, Clone)]
pub struct StoredZip {
    data: Vec<u8>,
    entries: HashMap<String, Entry>,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn bad(message: &str) -> ContainerError {
    ContainerError::Zip(message.to_owned())
}

impl StoredZip {
    /// Parses the central directory of `data`.
    pub fn open(data: Vec<u8>) -> Result<Self, ContainerError> {
        // The end record is in the last 22 + 65 535 (comment) bytes.
        let lowest = data.len().saturating_sub(22 + 65_535);
        let eocd = (lowest..=data.len().saturating_sub(22))
            .rev()
            .find(|&i| u32_at(&data, i) == Some(END_OF_CENTRAL_DIR))
            .ok_or_else(|| bad("no end of central directory"))?;
        let count =
            usize::from(u16_at(&data, eocd + 10).ok_or_else(|| bad("truncated end record"))?);
        let mut at = u32_at(&data, eocd + 16).ok_or_else(|| bad("truncated end record"))? as usize;
        let mut entries = HashMap::new();
        for _ in 0..count.min(MAX_ENTRIES) {
            let field =
                |off: usize| u32_at(&data, at + off).ok_or_else(|| bad("truncated central header"));
            let short = |off: usize| {
                u16_at(&data, at + off)
                    .map(usize::from)
                    .ok_or_else(|| bad("truncated central header"))
            };
            if field(0)? != CENTRAL_HEADER {
                return Err(bad("bad central header signature"));
            }
            let (method, crc) = (short(10)?, field(16)?);
            let (compressed, size) = (field(20)? as usize, field(24)? as usize);
            let (name_len, extra_len, comment_len) = (short(28)?, short(30)?, short(32)?);
            let local_offset = field(42)? as usize;
            let name = data
                .get(at + 46..at + 46 + name_len)
                .ok_or_else(|| bad("truncated entry name"))?;
            let name = String::from_utf8_lossy(name).into_owned();
            // Only stored entries are usable; others are skipped as absent.
            if method == 0 && compressed == size {
                entries.insert(
                    name,
                    Entry {
                        local_offset,
                        size,
                        crc,
                    },
                );
            }
            at += 46 + name_len + extra_len + comment_len;
        }
        Ok(Self { data, entries })
    }

    /// Names of the usable (stored) entries.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// The bytes of entry `name`, checked against its CRC-32.
    pub fn read(&self, name: &str) -> Result<&[u8], ContainerError> {
        let e = self
            .entries
            .get(name)
            .ok_or_else(|| ContainerError::Zip(format!("no stored entry {name:?}")))?;
        let d = &self.data;
        if u32_at(d, e.local_offset) != Some(LOCAL_HEADER) {
            return Err(bad("bad local header signature"));
        }
        let lens = u16_at(d, e.local_offset + 26).zip(u16_at(d, e.local_offset + 28));
        let (name_len, extra_len) = lens.ok_or_else(|| bad("truncated local header"))?;
        let start = e.local_offset + 30 + usize::from(name_len) + usize::from(extra_len);
        let bytes = d
            .get(start..start + e.size)
            .ok_or_else(|| bad("entry runs past the archive"))?;
        if crc32(bytes) != e.crc {
            return Err(ContainerError::Zip(format!("CRC mismatch in {name:?}")));
        }
        Ok(bytes)
    }
}

/// CRC-32 (IEEE 802.3, reflected), as zip uses.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}
