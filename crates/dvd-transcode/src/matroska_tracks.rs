//! Reads the track entries of a Matroska file (number, type, codec) with a
//! minimal EBML walk: EBML header, Segment, then the Segment's top-level
//! elements up to `Tracks`. ffprobe does not show Matroska track numbers,
//! so this is what maps ffprobe's stream order to track numbers.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::error::{Result, TranscodeError, io_err};

const SEGMENT: u32 = 0x1853_8067;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const TRACK_TYPE: u32 = 0x83;
const CODEC_ID: u32 = 0x86;
/// Top-level elements read before giving up on finding `Tracks`.
const MAX_TOP_LEVEL: usize = 64;
/// Largest `Tracks` element read into memory.
const MAX_TRACKS_SIZE: u64 = 16 << 20;

/// One track entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatroskaTrack {
    pub number: u64,
    /// 1 video, 2 audio, 17 subtitle.
    pub kind: u64,
    pub codec: String,
}

/// Track entries of `path`, in file order.
pub fn read_tracks(path: &Path) -> Result<Vec<MatroskaTrack>> {
    let bad = |m: &str| TranscodeError::Probe {
        file: path.display().to_string(),
        message: m.to_owned(),
    };
    let file = File::open(path).map_err(io_err(path))?;
    let mut r = BufReader::new(file);
    let (_, header_size) = element_header(&mut r).map_err(io_err(path))?;
    skip(&mut r, header_size).map_err(io_err(path))?;
    let (id, _) = element_header(&mut r).map_err(io_err(path))?;
    if id != SEGMENT {
        return Err(bad("no Segment after the EBML header"));
    }
    for _ in 0..MAX_TOP_LEVEL {
        let (id, size) = element_header(&mut r).map_err(io_err(path))?;
        if id != TRACKS {
            skip(&mut r, size).map_err(io_err(path))?;
            continue;
        }
        let size = size.ok_or_else(|| bad("Tracks of unknown size"))?;
        if size > MAX_TRACKS_SIZE {
            return Err(bad("Tracks element too large"));
        }
        let mut body = vec![0u8; size as usize];
        r.read_exact(&mut body).map_err(io_err(path))?;
        return parse_tracks(&body).ok_or_else(|| bad("malformed Tracks element"));
    }
    Err(bad("no Tracks element"))
}

/// Parses the body of a `Tracks` element.
pub fn parse_tracks(body: &[u8]) -> Option<Vec<MatroskaTrack>> {
    let mut tracks = Vec::new();
    for (id, data) in children(body)? {
        if id != TRACK_ENTRY {
            continue;
        }
        let mut t = MatroskaTrack {
            number: 0,
            kind: 0,
            codec: String::new(),
        };
        for (id, value) in children(data)? {
            match id {
                TRACK_NUMBER => t.number = uint(value),
                TRACK_TYPE => t.kind = uint(value),
                CODEC_ID => t.codec = String::from_utf8_lossy(value).into_owned(),
                _ => {}
            }
        }
        tracks.push(t);
    }
    Some(tracks)
}

/// Splits an element body into (id, data) children.
fn children(mut body: &[u8]) -> Option<Vec<(u32, &[u8])>> {
    let mut out = Vec::new();
    while !body.is_empty() {
        let (id, id_len) = vint(body, false)?;
        let (size, size_len) = vint(body.get(id_len..)?, true)?;
        let start = id_len + size_len;
        let end = start.checked_add(usize::try_from(size).ok()?)?;
        out.push((u32::try_from(id).ok()?, body.get(start..end)?));
        body = &body[end..];
    }
    Some(out)
}

/// A variable-length integer: returns (value, length). Element ids keep
/// their marker bit; sizes drop it.
fn vint(bytes: &[u8], strip_marker: bool) -> Option<(u64, usize)> {
    let first = *bytes.first()?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 {
        return None;
    }
    let mut value = u64::from(if strip_marker {
        // An 8-byte size has no value bits in its first byte.
        first & 0xFFu8.checked_shr(len as u32).unwrap_or(0)
    } else {
        first
    });
    for &b in bytes.get(1..len)? {
        value = value << 8 | u64::from(b);
    }
    Some((value, len))
}

fn uint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |v, &b| v << 8 | u64::from(b))
}

/// Reads an element header from a stream: (id, size); `None` size means unknown.
fn element_header(r: &mut impl Read) -> std::io::Result<(u32, Option<u64>)> {
    let mut buf = [0u8; 12];
    r.read_exact(&mut buf[..1])?;
    let id_len = buf[0].leading_zeros() as usize + 1;
    r.read_exact(&mut buf[1..id_len.min(4)])?;
    let (id, _) = vint(&buf[..id_len.min(4)], false).ok_or_else(invalid)?;
    r.read_exact(&mut buf[4..5])?;
    let size_len = buf[4].leading_zeros() as usize + 1;
    if size_len > 8 {
        return Err(invalid());
    }
    r.read_exact(&mut buf[5..4 + size_len])?;
    let (size, _) = vint(&buf[4..4 + size_len], true).ok_or_else(invalid)?;
    let unknown = size == (1u64 << (7 * size_len)) - 1;
    Ok((id as u32, (!unknown).then_some(size)))
}

fn skip<R: Read + Seek>(r: &mut R, size: Option<u64>) -> std::io::Result<()> {
    let size = size.ok_or_else(invalid)?;
    r.seek(SeekFrom::Current(
        i64::try_from(size).map_err(|_| invalid())?,
    ))
    .map(|_| ())
}

fn invalid() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, "malformed EBML element")
}
