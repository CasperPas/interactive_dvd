//! Nero NRG container: footer sniff and chunk-table walk.
//!
//! An NRG file has no header: raw track sectors come first, then a chain
//! of counted chunks (`4-byte id, BE u32 size, payload`), then a footer
//! pointing at the first chunk (`NER5` + u64 offset, last 12 bytes; or
//! old `NERO` + u32 offset, last 8 bytes). This module parses that table
//! far enough to list the disc-at-once (DAO) tracks; payload sectors are
//! read by [`super::nrg_reader::NrgReader`].
//!
//! Layout facts cross-checked against the ReverseEngineering wiki NRG
//! page and a real file's decoded chunk table (see plan
//! `261212-0452-nrg-disc-image-support`). Implemented from those facts;
//! no code ported from other NRG tools.

use std::io::{Read, Seek, SeekFrom};

use super::iso9660_directory::read_exact_at;
use crate::error::{ParseError, Result};

/// Upper bound on chunks walked; a real chunk table has a handful.
const MAX_CHUNKS: usize = 4096;
/// Upper bound on tracks in one DAO session chunk.
const MAX_TRACKS_PER_SESSION: u64 = 512;
/// Upper bound on cue entries held for one session (2 per real track).
const MAX_CUE_ENTRIES: u64 = 8192;
/// DAO session header before the per-track entries.
const DAO_HEADER_LEN: u64 = 22;
/// Per-track entry sizes: v2 `DAOX`, v1 `DAOI`.
const DAOX_ENTRY_LEN: u64 = 42;
const DAOI_ENTRY_LEN: u64 = 30;
/// Control byte bit marking a data (as opposed to audio) track in CUES/CUEX.
const CUE_DATA_CONTROL: u8 = 0x40;

/// One DAO track: where its sectors sit in the NRG file.
#[derive(Debug, Clone)]
pub struct NrgTrack {
    /// Bytes per stored sector (2048/2336/2352/2448 in supported images).
    pub sector_size: u64,
    /// File offset of index 1 (the track's sector 0); index 0 is the
    /// pregap and is never used as sector 0.
    pub index1_offset: u64,
    /// File offset just past the track's last sector.
    pub end_offset: u64,
    /// True when a CUES/CUEX entry for this track has the data bit set.
    pub data_candidate: bool,
    /// Disc-absolute LBA of index 1 from CUEX (0 when no cue entry).
    /// ISO 9660 extents on a mixed-mode CD count from disc start, not
    /// from this track: the sample's root directory extent is absolute.
    pub disc_lba: u64,
}

/// The parsed NRG chunk table.
#[derive(Debug, Default)]
pub struct NrgImage {
    pub tracks: Vec<NrgTrack>,
    /// Track-at-once chunks (ETNF/ETN2) were present.
    pub has_tao: bool,
    /// Any CUES/CUEX chunk was present.
    pub saw_cuex: bool,
}

fn be16(bytes: &[u8]) -> u64 {
    u64::from(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn be32(bytes: &[u8]) -> u64 {
    u64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn be64(bytes: &[u8]) -> u64 {
    u64::from_be_bytes(bytes[..8].try_into().expect("8-byte slice"))
}

/// Decodes a BCD track number; the lead-out marker 0xAA has no number.
fn bcd_track(byte: u8) -> Option<u32> {
    if byte == 0xAA {
        return None;
    }
    Some(u32::from(byte >> 4) * 10 + u32::from(byte & 0x0F))
}

/// Sniffs the NRG footer at the end of `image` and, if present, walks the
/// chunk table. `Ok(None)` means "not an NRG file" (caller falls back to
/// the ISO backend); a present-but-malformed table is an error.
pub fn parse<R: Read + Seek>(image: &mut R, label: &str) -> Result<Option<NrgImage>> {
    let file_size = image
        .seek(SeekFrom::End(0))
        .map_err(|e| ParseError::io(label, e))?;
    if file_size < 8 {
        return Ok(None);
    }
    // New footer first: its 12 bytes end where the old 8-byte form would
    // start, so anchoring at EOF keeps the two unambiguous.
    let (first_chunk, footer_start) = if file_size >= 12 {
        let mut tail = [0u8; 12];
        read_exact_at(image, label, file_size - 12, &mut tail)?;
        if &tail[0..4] == b"NER5" {
            (be64(&tail[4..12]), file_size - 12)
        } else {
            let mut tail8 = [0u8; 8];
            read_exact_at(image, label, file_size - 8, &mut tail8)?;
            if &tail8[0..4] != b"NERO" {
                return Ok(None);
            }
            (be32(&tail8[4..8]), file_size - 8)
        }
    } else {
        let mut tail8 = [0u8; 8];
        read_exact_at(image, label, file_size - 8, &mut tail8)?;
        if &tail8[0..4] != b"NERO" {
            return Ok(None);
        }
        (be32(&tail8[4..8]), file_size - 8)
    };
    if first_chunk >= footer_start {
        return Err(ParseError::invalid(
            label,
            footer_start,
            "NRG footer offset points past the chunk table",
        ));
    }
    Ok(Some(walk_chunks(image, label, first_chunk, footer_start)?))
}

fn walk_chunks<R: Read + Seek>(
    image: &mut R,
    label: &str,
    first_chunk: u64,
    footer_start: u64,
) -> Result<NrgImage> {
    let mut parsed = NrgImage::default();
    // (control, BCD track, BCD index, LBA) from CUEX since the last DAOX.
    let mut pending_cuex: Vec<(u8, u8, u8, i32)> = Vec::new();
    let mut pos = first_chunk;
    let mut saw_end = false;
    for _ in 0..MAX_CHUNKS {
        if pos.checked_add(8).is_none_or(|end| end > footer_start) {
            break;
        }
        let mut header = [0u8; 8];
        read_exact_at(image, label, pos, &mut header)?;
        let id = &header[0..4];
        let len = be32(&header[4..8]);
        let body_start = pos + 8;
        let chunk_end = body_start
            .checked_add(len)
            .filter(|end| *end <= footer_start)
            .ok_or_else(|| {
                ParseError::invalid(
                    label,
                    pos,
                    format!("NRG chunk {} runs past the footer", String::from_utf8_lossy(id)),
                )
            })?;
        match id {
            b"END!" => {
                saw_end = true;
                break;
            }
            b"CUEX" | b"CUES" => {
                parsed.saw_cuex = true;
                if !len.is_multiple_of(8) {
                    return Err(ParseError::invalid(
                        label,
                        pos,
                        "NRG cue chunk size is not a multiple of 8",
                    ));
                }
                if pending_cuex.len() as u64 + len / 8 > MAX_CUE_ENTRIES {
                    return Err(ParseError::invalid(
                        label,
                        pos,
                        "NRG cue chunk claims too many entries",
                    ));
                }
                for index in 0..len / 8 {
                    let mut entry = [0u8; 8];
                    read_exact_at(image, label, body_start + index * 8, &mut entry)?;
                    pending_cuex.push((entry[0], entry[1], entry[2], i32::from_be_bytes(entry[4..8].try_into().expect("4-byte slice"))));
                }
            }
            b"DAOX" | b"DAOI" => {
                let (entry_len, wide) = if id == b"DAOX" {
                    (DAOX_ENTRY_LEN, true)
                } else {
                    (DAOI_ENTRY_LEN, false)
                };
                parse_dao(
                    image,
                    label,
                    body_start,
                    len,
                    entry_len,
                    wide,
                    first_chunk,
                    &pending_cuex,
                    &mut parsed.tracks,
                )?;
                pending_cuex.clear();
            }
            b"ETNF" | b"ETN2" => parsed.has_tao = true,
            _ => {}
        }
        pos = chunk_end;
    }
    if !saw_end {
        return Err(ParseError::invalid(
            label,
            first_chunk,
            "NRG chunk list has no END! chunk",
        ));
    }
    Ok(parsed)
}

/// Parses one DAO chunk body: 22-byte header, then fixed-size track
/// entries (sector size, then index-0/index-1/end file offsets).
#[allow(clippy::too_many_arguments)]
fn parse_dao<R: Read + Seek>(
    image: &mut R,
    label: &str,
    body_start: u64,
    len: u64,
    entry_len: u64,
    wide: bool,
    first_chunk: u64,
    pending_cuex: &[(u8, u8, u8, i32)],
    tracks: &mut Vec<NrgTrack>,
) -> Result<()> {
    if len < DAO_HEADER_LEN || !(len - DAO_HEADER_LEN).is_multiple_of(entry_len) {
        return Err(ParseError::invalid(
            label,
            body_start,
            "NRG DAO chunk size does not fit whole track entries",
        ));
    }
    let count = (len - DAO_HEADER_LEN) / entry_len;
    if count == 0 || count > MAX_TRACKS_PER_SESSION {
        return Err(ParseError::invalid(
            label,
            body_start,
            format!("NRG DAO chunk claims {count} tracks"),
        ));
    }
    let mut header = [0u8; 22];
    read_exact_at(image, label, body_start, &mut header)?;
    // First track number is a plain binary value (unlike CUEX's BCD).
    let first_track = u32::from(header[20]);
    let offset_len = if wide { 8 } else { 4 };
    for index in 0..count {
        let entry_start = body_start + DAO_HEADER_LEN + index * entry_len;
        let mut entry = [0u8; 42];
        read_exact_at(image, label, entry_start, &mut entry[..entry_len as usize])?;
        let read_offset = |at: u64| -> u64 {
            let slice = &entry[(18 + at * offset_len) as usize..][..offset_len as usize];
            if wide {
                be64(slice)
            } else {
                be32(slice)
            }
        };
        let index1_offset = read_offset(1);
        let end_offset = read_offset(2);
        if end_offset <= index1_offset || end_offset > first_chunk {
            return Err(ParseError::invalid(
                label,
                entry_start,
                format!(
                    "NRG track {} ends at {end_offset}, outside the image data",
                    first_track + index as u32
                ),
            ));
        }
        let track_number = first_track + index as u32;
        let data_candidate = pending_cuex
            .iter()
            .any(|&(control, bcd, _, _)| control & CUE_DATA_CONTROL != 0 && bcd_track(bcd) == Some(track_number));
        // Index-1 cue entry (BCD index 1) carries the disc-absolute LBA.
        let disc_lba = pending_cuex
            .iter()
            .find(|&&(_, bcd, index_bcd, _)| index_bcd == 1 && bcd_track(bcd) == Some(track_number))
            .map_or(0, |&(_, _, _, lba)| lba.max(0) as u64);
        tracks.push(NrgTrack {
            sector_size: be16(&entry[12..14]),
            index1_offset,
            end_offset,
            data_candidate,
            disc_lba,
        });
    }
    Ok(())
}
