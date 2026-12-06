//! Minimal EBML element reading: variable-length ids and sizes, unsigned
//! integers, strings, and walking an element's children by size.

use std::io::{Read, Seek, SeekFrom};

use super::container_error::ContainerError;

/// One element header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ElementHeader {
    /// Element id including its length marker bits (as the specs write it).
    pub id: u32,
    /// Data size; `None` for the "unknown size" value.
    pub size: Option<u64>,
    /// File offset of the element's data.
    pub data_start: u64,
}

impl ElementHeader {
    pub fn end(&self) -> Option<u64> {
        self.size.and_then(|s| self.data_start.checked_add(s))
    }
}

fn read_byte(r: &mut impl Read) -> Result<u8, ContainerError> {
    let mut b = [0u8];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

/// Reads an element id (1 to 4 bytes, marker bits kept).
pub(crate) fn read_element_id(r: &mut impl Read) -> Result<u32, ContainerError> {
    let first = read_byte(r)?;
    let len = first.leading_zeros() + 1;
    if len > 4 {
        return Err(ContainerError::malformed(format!(
            "invalid element id byte {first:#04x}"
        )));
    }
    let mut id = u32::from(first);
    for _ in 1..len {
        id = (id << 8) | u32::from(read_byte(r)?);
    }
    Ok(id)
}

/// Reads an element size (1 to 8 bytes); all value bits set means unknown.
pub(crate) fn read_element_size(r: &mut impl Read) -> Result<Option<u64>, ContainerError> {
    let first = read_byte(r)?;
    let len = first.leading_zeros() + 1;
    if len > 8 {
        return Err(ContainerError::malformed("invalid element size byte 0x00"));
    }
    let mask = 0xffu8.checked_shr(len).unwrap_or(0);
    let mut value = u64::from(first & mask);
    let mut all_ones = first & mask == mask;
    for _ in 1..len {
        let b = read_byte(r)?;
        all_ones &= b == 0xff;
        value = (value << 8) | u64::from(b);
    }
    Ok(if all_ones { None } else { Some(value) })
}

/// Reads the element header at the current position.
pub(crate) fn read_header<R: Read + Seek>(r: &mut R) -> Result<ElementHeader, ContainerError> {
    let id = read_element_id(r)?;
    let size = read_element_size(r)?;
    let data_start = r.stream_position()?;
    Ok(ElementHeader {
        id,
        size,
        data_start,
    })
}

/// Reads the element header at `offset`.
pub(crate) fn read_header_at<R: Read + Seek>(
    r: &mut R,
    offset: u64,
) -> Result<ElementHeader, ContainerError> {
    r.seek(SeekFrom::Start(offset))?;
    read_header(r)
}

/// Reads an unsigned integer element body of `size` bytes (at most 8).
pub(crate) fn read_uint(r: &mut impl Read, size: u64) -> Result<u64, ContainerError> {
    if size > 8 {
        return Err(ContainerError::malformed(format!("{size}-byte integer")));
    }
    let mut value = 0u64;
    for _ in 0..size {
        value = (value << 8) | u64::from(read_byte(r)?);
    }
    Ok(value)
}

/// Reads a string element body of `size` bytes, at most `cap`.
pub(crate) fn read_string(
    r: &mut impl Read,
    size: u64,
    cap: u64,
) -> Result<String, ContainerError> {
    ContainerError::check_size("string element", size, cap)?;
    let mut bytes = vec![0u8; size as usize];
    r.read_exact(&mut bytes)?;
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Calls `f` for each child of the element spanning `[start, end)`, with
/// the reader positioned at the child's data. Children must have a known
/// size inside the parent; at most `max_children` are visited.
pub(crate) fn for_each_child<R: Read + Seek>(
    r: &mut R,
    start: u64,
    end: u64,
    max_children: usize,
    mut f: impl FnMut(&mut R, &ElementHeader) -> Result<(), ContainerError>,
) -> Result<(), ContainerError> {
    let mut pos = start;
    let mut count = 0usize;
    while pos < end {
        let header = read_header_at(r, pos)?;
        let child_end = header.end().filter(|&e| e <= end).ok_or_else(|| {
            ContainerError::malformed(format!("child {:#x} overruns its parent", header.id))
        })?;
        count += 1;
        if count > max_children {
            return Err(ContainerError::malformed(format!(
                "more than {max_children} child elements"
            )));
        }
        f(r, &header)?;
        pos = child_end;
    }
    Ok(())
}
