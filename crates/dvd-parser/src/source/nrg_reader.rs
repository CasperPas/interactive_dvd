//! [`NrgReader`]: one NRG data track presented as a virtual ISO image.
//!
//! The reader maps a byte position in the virtual image (2048-byte
//! payload sectors concatenated) to the stored track: sector `n` lives
//! at `track_offset + n * sector_size + payload_offset`, and the
//! sync/header/ECC/subchannel bytes between payloads are skipped.
//! Payload offset by stored size: 2048→0, 2336→8 (subheader only),
//! 2352/2448→16 (Mode 1) or 24 (Mode 2 Form 1) from the mode byte after
//! the sync pattern. When a volume descriptor can be found in sectors
//! 16..40 it arbitrates between candidate offsets; Mode 2 Form 2 tracks
//! (2324-byte payloads) are rejected.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

use super::iso9660_directory::read_exact_at;
use super::nrg_chunks::NrgTrack;
use crate::error::{ParseError, Result};

/// User-data bytes per sector in every supported layout.
const PAYLOAD_LEN: u64 = 2048;
const SYNC_PATTERN: [u8; 12] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

/// A seekable reader over one NRG track's payload sectors.
///
/// The virtual image uses disc-absolute sector numbers: sector
/// `track.disc_lba` is this track's sector 0 (0 for a single-track
/// DVD image), sectors before it read as zeros, and ISO extents —
/// absolute on a mixed-mode CD — land on the right payloads.
#[derive(Debug)]
pub struct NrgReader<R> {
    inner: R,
    label: String,
    track_offset: u64,
    sector_size: u64,
    payload_offset: u64,
    disc_lba: u64,
    virtual_size: u64,
    pos: u64,
}

impl<R: Read + Seek> NrgReader<R> {
    /// Wraps `inner` (positioned anywhere) as the virtual image of `track`.
    pub fn new(mut inner: R, label: String, track: &NrgTrack) -> Result<Self> {
        if !matches!(track.sector_size, 2048 | 2336 | 2352 | 2448) {
            return Err(ParseError::invalid(
                &label,
                track.index1_offset,
                format!("unsupported NRG sector size {}", track.sector_size),
            ));
        }
        if !(track.end_offset - track.index1_offset).is_multiple_of(track.sector_size) {
            return Err(ParseError::invalid(
                &label,
                track.index1_offset,
                format!(
                    "NRG track size {} is not a whole number of {}-byte sectors",
                    track.end_offset - track.index1_offset,
                    track.sector_size
                ),
            ));
        }
        let sectors = (track.end_offset - track.index1_offset) / track.sector_size;
        let payload_offset = resolve_payload_offset(&mut inner, &label, track, sectors)?;
        let virtual_size = sectors
            .checked_add(track.disc_lba)
            .and_then(|s| s.checked_mul(PAYLOAD_LEN))
            .ok_or_else(|| ParseError::invalid(&label, track.index1_offset, "NRG track too large"))?;
        Ok(Self {
            inner,
            label,
            track_offset: track.index1_offset,
            sector_size: track.sector_size,
            payload_offset,
            disc_lba: track.disc_lba,
            virtual_size,
            pos: 0,
        })
    }

    fn file_offset(&self, virtual_pos: u64) -> io::Result<u64> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "NRG seek overflow");
        let sector = virtual_pos / PAYLOAD_LEN - self.disc_lba;
        let within = virtual_pos % PAYLOAD_LEN;
        self.track_offset
            .checked_add(sector.checked_mul(self.sector_size).ok_or_else(invalid)?)
            .and_then(|v| v.checked_add(self.payload_offset))
            .and_then(|v| v.checked_add(within))
            .ok_or_else(invalid)
    }
}

impl<R: Read + Seek> Read for NrgReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut done = 0usize;
        while done < buf.len() && self.pos < self.virtual_size {
            // Sectors before this track (other tracks' disc space) read
            // as zeros; the ISO layer never reads them once it knows
            // the volume base, but the byte stream stays well-defined.
            let base_bytes = self.disc_lba * PAYLOAD_LEN;
            if self.pos < base_bytes {
                let take = ((base_bytes - self.pos) as usize).min(buf.len() - done);
                buf[done..done + take].fill(0);
                done += take;
                self.pos += take as u64;
                continue;
            }
            let within = (self.pos % PAYLOAD_LEN) as usize;
            let take = ((PAYLOAD_LEN as usize - within).min(buf.len() - done))
                .min((self.virtual_size - self.pos) as usize);
            self.inner.seek(SeekFrom::Start(self.file_offset(self.pos)?))?;
            let mut filled = 0usize;
            while filled < take {
                let read = self.inner.read(&mut buf[done + filled..done + take])?;
                if read == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        format!("NRG track ended early in {}", self.label),
                    ));
                }
                filled += read;
            }
            done += take;
            self.pos += take as u64;
        }
        Ok(done)
    }
}

impl<R: Read + Seek> Seek for NrgReader<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let base: i128 = match position {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::End(delta) => self.virtual_size as i128 + delta as i128,
            SeekFrom::Current(delta) => self.pos as i128 + delta as i128,
        };
        if base < 0 || base > u64::MAX as i128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "NRG seek outside the image",
            ));
        }
        self.pos = base as u64;
        Ok(self.pos)
    }
}

/// Form 2 check: the XA submode byte's form bit (at `byte` in the sector).
fn is_form2(sector: &[u8], byte: usize) -> bool {
    sector.get(byte).is_some_and(|submode| submode & 0x20 != 0)
}

/// Decides the payload offset inside a stored sector (see module docs).
fn resolve_payload_offset<R: Read + Seek>(
    inner: &mut R,
    label: &str,
    track: &NrgTrack,
    sectors: u64,
) -> Result<u64> {
    let size = track.sector_size;
    let mut sector0 = |len: usize| -> Option<Vec<u8>> {
        let mut buf = vec![0u8; len];
        read_exact_at(inner, label, track.index1_offset, &mut buf).ok().map(|()| buf)
    };
    let (computed, form2): (Option<u64>, bool) = match size {
        2048 => (Some(0), false),
        2336 => {
            let form2 = sector0(8).is_some_and(|s| is_form2(&s, 2));
            (Some(8), form2)
        }
        2352 | 2448 => match sector0(24) {
            Some(s) if s[0..12] == SYNC_PATTERN && (s[15] == 1 || s[15] == 2) => {
                (Some(if s[15] == 1 { 16 } else { 24 }), s[15] == 2 && is_form2(&s, 18))
            }
            _ => (None, false),
        },
        _ => {
            return Err(ParseError::invalid(
                label,
                track.index1_offset,
                format!("unsupported NRG sector size {size}"),
            ));
        }
    };
    if form2 {
        return Err(ParseError::NotDvdSource {
            path: PathBuf::from(label),
            reason: "NRG data track is Mode 2 Form 2, not a 2048-byte payload track".to_owned(),
        });
    }
    // A volume descriptor at track sectors 16..40 confirms the offset
    // empirically; try the computed offset first, then the others the
    // stored size allows. UDF-only tracks have no CD001 here and fall
    // through to the computed offset (the ISO layer reports UDF-only).
    if sectors >= 17 {
        let mut candidates: Vec<u64> = computed.into_iter().collect();
        let extra: Vec<u64> = match size {
            2336 => vec![8],
            2352 | 2448 => vec![16, 24],
            _ => vec![0],
        };
        for candidate in extra {
            if !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        }
        for candidate in candidates {
            for sector in 16..sectors.min(40) {
                let at = track.index1_offset + sector * size + candidate;
                let mut descriptor = [0u8; 6];
                if read_exact_at(inner, label, at, &mut descriptor).is_ok()
                    && descriptor[0] == 1
                    && &descriptor[1..6] == b"CD001"
                {
                    return Ok(candidate);
                }
            }
        }
    }
    computed.ok_or_else(|| {
        ParseError::invalid(
            label,
            track.index1_offset,
            format!("cannot determine the payload layout of this {size}-byte NRG track"),
        )
    })
}
