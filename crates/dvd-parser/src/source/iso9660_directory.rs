//! ISO 9660 directory records (ECMA-119 section 9.1).
//!
//! Multi-byte fields are stored in both byte orders; the little-endian half
//! is read. Records never cross a logical block: a zero length byte means
//! "skip to the next block".

use std::io::{Read, Seek, SeekFrom};

use crate::error::{ParseError, Result};

/// Smallest legal directory record (fixed part plus a one-byte name).
const MIN_RECORD_LEN: usize = 34;
/// Upper bound on a directory's size; real `VIDEO_TS` directories are tiny.
const MAX_DIRECTORY_BYTES: u64 = 4 * 1024 * 1024;
/// File flag: entry is a directory.
const FLAG_DIRECTORY: u8 = 0x02;
/// File flag: more records for this file follow (multi-extent file).
const FLAG_MULTI_EXTENT: u8 = 0x80;

/// The fields of one directory record that the DVD reader needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryRecord {
    /// Upper-case name without the `;1` version suffix or a trailing dot.
    pub name: String,
    pub extent_lba: u64,
    pub data_length: u64,
    pub is_directory: bool,
    /// Set on every record of a multi-extent file except the last.
    pub multi_extent: bool,
}

impl DirectoryRecord {
    /// Parses a record from `bytes`; `offset` locates it in the image for errors.
    pub fn parse(bytes: &[u8], label: &str, offset: u64) -> Result<Self> {
        let invalid = |reason: &str| {
            ParseError::invalid(label, offset, format!("directory record: {reason}"))
        };
        let len = usize::from(*bytes.first().ok_or_else(|| invalid("empty"))?);
        if len < MIN_RECORD_LEN || len > bytes.len() {
            return Err(invalid("bad record length"));
        }
        let name_len = usize::from(bytes[32]);
        if 33 + name_len > len {
            return Err(invalid("name runs past the record"));
        }
        let le32 = |at: usize| {
            u64::from(u32::from_le_bytes([
                bytes[at],
                bytes[at + 1],
                bytes[at + 2],
                bytes[at + 3],
            ]))
        };
        Ok(Self {
            name: clean_name(&bytes[33..33 + name_len]),
            extent_lba: le32(2),
            data_length: le32(10),
            is_directory: bytes[25] & FLAG_DIRECTORY != 0,
            multi_extent: bytes[25] & FLAG_MULTI_EXTENT != 0,
        })
    }

    /// True for the `.` and `..` entries, whose names are the bytes 0 and 1.
    fn is_self_or_parent(&self) -> bool {
        self.name == "\u{0}" || self.name == "\u{1}"
    }
}

/// Parses every record of a directory extent, skipping `.` and `..`.
pub fn parse_directory(
    bytes: &[u8],
    label: &str,
    base: u64,
    block_size: usize,
) -> Result<Vec<DirectoryRecord>> {
    let mut records = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let len = usize::from(bytes[pos]);
        if len == 0 {
            // Padding up to the next logical block.
            pos = (pos / block_size + 1) * block_size;
            continue;
        }
        let record = DirectoryRecord::parse(&bytes[pos..], label, base + pos as u64)?;
        if !record.is_self_or_parent() {
            records.push(record);
        }
        pos += len;
    }
    Ok(records)
}

/// Turns an on-disc identifier like `VTS_01_0.IFO;1` into `VTS_01_0.IFO`.
fn clean_name(raw: &[u8]) -> String {
    let text: String = raw.iter().map(|&b| char::from(b)).collect();
    let without_version = text.split(';').next().unwrap_or_default();
    without_version.trim_end_matches('.').to_ascii_uppercase()
}

/// Reads directory extents from the image.
pub struct DirReader<'a, R> {
    pub image: &'a mut R,
    pub label: &'a str,
    pub block_size: u64,
    pub image_size: u64,
}

impl<R: Read + Seek> DirReader<'_, R> {
    /// Reads and parses the directory described by `dir`.
    pub fn read_dir(&mut self, dir: &DirectoryRecord) -> Result<Vec<DirectoryRecord>> {
        let start = dir.extent_lba * self.block_size;
        if dir.data_length > MAX_DIRECTORY_BYTES
            || start.saturating_add(dir.data_length) > self.image_size
        {
            return Err(ParseError::invalid(
                self.label,
                start,
                format!("directory {} has an impossible extent", dir.name),
            ));
        }
        let mut bytes = vec![0u8; dir.data_length as usize];
        read_exact_at(self.image, self.label, start, &mut bytes)?;
        parse_directory(&bytes, self.label, start, self.block_size as usize)
    }
}

/// Seeks to `offset` and fills `buf`, labelling I/O errors with `label`.
pub fn read_exact_at<R: Read + Seek>(
    image: &mut R,
    label: &str,
    offset: u64,
    buf: &mut [u8],
) -> Result<()> {
    image
        .seek(SeekFrom::Start(offset))
        .and_then(|_| image.read_exact(buf))
        .map_err(|e| ParseError::io(label, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &[u8], lba: u32, size: u32, flags: u8) -> Vec<u8> {
        let len = 33 + name.len() + (name.len() + 1) % 2;
        let mut r = vec![0u8; len];
        r[0] = len as u8;
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[10..14].copy_from_slice(&size.to_le_bytes());
        r[25] = flags;
        r[32] = name.len() as u8;
        r[33..33 + name.len()].copy_from_slice(name);
        r
    }

    #[test]
    fn strips_version_and_skips_dot_entries() {
        let mut dir = record(&[0], 20, 2048, FLAG_DIRECTORY);
        dir.extend(record(&[1], 20, 2048, FLAG_DIRECTORY));
        dir.extend(record(b"video_ts.ifo;1", 30, 4096, 0));
        dir.resize(2048, 0);
        let records = parse_directory(&dir, "img", 0, 2048).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].name, "VIDEO_TS.IFO");
        assert_eq!((records[0].extent_lba, records[0].data_length), (30, 4096));
    }

    #[test]
    fn truncated_record_is_an_error_not_a_panic() {
        let mut bytes = record(b"A.IFO;1", 1, 1, 0);
        bytes[32] = 200;
        assert!(parse_directory(&bytes, "img", 0, 2048).is_err());
        assert!(parse_directory(&[40, 0, 0], "img", 0, 2048).is_err());
    }
}
