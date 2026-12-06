//! Big-endian cursor over an in-memory IFO file.
//!
//! All reads are bounds-checked. A failed read returns an error that names the
//! file and the absolute byte offset, never a panic. The cursor is cheap to
//! clone, so table parsers take a positioned copy instead of mutating shared state.

use crate::error::{ParseError, Result};

/// Size of one DVD logical sector in bytes.
pub const SECTOR_SIZE: usize = 2048;

/// Bounds-checked big-endian reader over a whole IFO file.
#[derive(Debug, Clone)]
pub struct ByteReader<'a> {
    file: &'a str,
    data: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    /// Creates a reader positioned at the start of `data`, the bytes of `file`.
    pub fn new(file: &'a str, data: &'a [u8]) -> Self {
        Self { file, data, pos: 0 }
    }

    /// Name of the file being read, for error messages.
    pub fn file(&self) -> &'a str {
        self.file
    }

    /// Total length of the underlying file in bytes.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// True when the underlying file is empty.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Current absolute position.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Returns a copy of this reader positioned at absolute `offset`.
    pub fn at(&self, offset: usize) -> Result<Self> {
        if offset > self.data.len() {
            return Err(self.out_of_bounds(offset, 0));
        }
        Ok(Self {
            pos: offset,
            ..self.clone()
        })
    }

    /// Advances the cursor by `count` bytes.
    pub fn skip(&mut self, count: usize) -> Result<()> {
        self.bytes(count).map(|_| ())
    }

    /// Reads `count` raw bytes.
    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(count)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| self.out_of_bounds(self.pos, count))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    /// Reads a fixed-size byte array.
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    /// Reads one byte.
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    /// Reads a big-endian 16-bit value.
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    /// Reads a big-endian 32-bit value.
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    /// Reads a big-endian 64-bit value.
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    /// Fails unless `count` entries of `entry_size` bytes fit between the
    /// cursor and `limit` (an absolute end offset, exclusive). Called before
    /// any allocation sized by a count read from the file.
    pub fn ensure_table_fits(&self, count: usize, entry_size: usize, limit: usize) -> Result<()> {
        let limit = limit.min(self.data.len());
        let needed = count.saturating_mul(entry_size);
        if self.pos.saturating_add(needed) > limit {
            return Err(self.invalid(format!(
                "table of {count} entries x {entry_size} bytes does not fit before offset {limit:#x}"
            )));
        }
        Ok(())
    }

    /// Builds an [`ParseError::Invalid`] at the current position.
    pub fn invalid(&self, reason: impl Into<String>) -> ParseError {
        ParseError::invalid(self.file, self.pos as u64, reason)
    }

    fn out_of_bounds(&self, offset: usize, len: usize) -> ParseError {
        ParseError::OutOfBounds {
            file: self.file.to_owned(),
            offset: offset as u64,
            len: len as u64,
            size: self.data.len() as u64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_big_endian_values_in_sequence() {
        let data = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07];
        let mut r = ByteReader::new("T.IFO", &data);
        assert_eq!(r.u8().unwrap(), 0x01);
        assert_eq!(r.u16().unwrap(), 0x0203);
        assert_eq!(r.u32().unwrap(), 0x0405_0607);
        assert_eq!(r.position(), 7);
    }

    #[test]
    fn read_past_end_reports_file_and_offset() {
        let data = [0u8; 3];
        let mut r = ByteReader::new("T.IFO", &data).at(2).unwrap();
        let err = r.u16().unwrap_err();
        match err {
            ParseError::OutOfBounds {
                file, offset, len, ..
            } => {
                assert_eq!(file, "T.IFO");
                assert_eq!(offset, 2);
                assert_eq!(len, 2);
            }
            other => panic!("unexpected error {other:?}"),
        }
    }

    #[test]
    fn seeking_beyond_end_fails() {
        let data = [0u8; 4];
        assert!(ByteReader::new("T.IFO", &data).at(5).is_err());
        assert!(ByteReader::new("T.IFO", &data).at(4).is_ok());
    }

    #[test]
    fn huge_skip_does_not_overflow() {
        let data = [0u8; 4];
        let mut r = ByteReader::new("T.IFO", &data).at(1).unwrap();
        assert!(r.skip(usize::MAX).is_err());
    }

    #[test]
    fn table_size_guard_rejects_oversized_counts() {
        let data = [0u8; 16];
        let r = ByteReader::new("T.IFO", &data).at(8).unwrap();
        assert!(r.ensure_table_fits(2, 4, 16).is_ok());
        assert!(r.ensure_table_fits(3, 4, 16).is_err());
        assert!(r.ensure_table_fits(usize::MAX, 4, usize::MAX).is_err());
    }
}
