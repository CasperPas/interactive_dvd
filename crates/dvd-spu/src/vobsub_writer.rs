//! VobSub output for one title subpicture stream: a `.sub` program stream
//! holding the stream's packs and an `.idx` index carrying the PGC palette,
//! frame size and one `timestamp`/`filepos` line per subpicture unit.
//!
//! The pair is what ffmpeg muxes into a Matroska `S_VOBSUB` track with the
//! palette in CodecPrivate (a direct stream copy carries no palette).
//! Packs are copied whole; the stream's substream id is rewritten to 0x20
//! and the index names stream 0, so each pair holds exactly one stream.
//! Other packets that share a pack are turned into padding.

use std::io::{self, Write};

use dvd_parser::vob::{ElementaryStream, PACK_SIZE, pad_out_packet, pes_packets};

use crate::palette::RgbPalette;

/// Ticks of the 90 kHz clock per millisecond.
const TICKS_PER_MS: u64 = 90;

/// Fixed part of an `.idx` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdxHeader {
    pub width: u32,
    pub height: u32,
    pub palette: RgbPalette,
    /// Two-letter language code; `None` writes `un`.
    pub language: Option<String>,
}

/// Writes one `.idx`/`.sub` pair, pack by pack.
#[derive(Debug)]
pub struct VobSubWriter<I: Write, S: Write> {
    idx: I,
    sub: S,
    sub_pos: u64,
    stream: u8,
    /// PTS that maps to timestamp 0.
    origin_pts: u64,
    pub entries: u32,
}

impl<I: Write, S: Write> VobSubWriter<I, S> {
    /// Starts a pair for physical subpicture `stream`; timestamps are PTS
    /// minus `origin_pts` (earlier units are clamped to 0).
    pub fn new(
        mut idx: I,
        sub: S,
        header: &IdxHeader,
        stream: u8,
        origin_pts: u64,
    ) -> io::Result<Self> {
        let palette: Vec<String> = header
            .palette
            .iter()
            .map(|[r, g, b]| format!("{r:02x}{g:02x}{b:02x}"))
            .collect();
        let language = header
            .language
            .as_deref()
            .filter(|l| l.len() == 2 && l.bytes().all(|b| b.is_ascii_alphabetic()))
            .unwrap_or("un");
        write!(
            idx,
            "# VobSub index file, v7 (do not modify this line!)\nsize: {}x{}\npalette: {}\nlangidx: 0\nid: {language}, index: 0\n",
            header.width,
            header.height,
            palette.join(", ")
        )?;
        Ok(Self {
            idx,
            sub,
            sub_pos: 0,
            stream,
            origin_pts,
            entries: 0,
        })
    }

    /// Copies `pack` if it carries a packet of this writer's stream; a packet
    /// with a PTS starts a unit and gets an index line. Returns whether the
    /// pack was written.
    pub fn write_pack(&mut self, pack: &[u8]) -> io::Result<bool> {
        if pack.len() != PACK_SIZE {
            return Ok(false);
        }
        let mut copy = pack.to_vec();
        let mut found = false;
        let mut pts = None;
        for pes in pes_packets(pack) {
            if pes.elementary_stream() == ElementaryStream::Subpicture(self.stream) {
                found = true;
                pts = pts.or(pes.pts);
                // The substream byte directly follows the PES header.
                let header_len = pes.total_len - pes.payload.len() - 1;
                copy[pes.offset + header_len] = 0x20;
            } else if pes.elementary_stream() != ElementaryStream::Padding {
                pad_out_packet(&mut copy, pes.offset, pes.total_len);
            }
        }
        if !found {
            return Ok(false);
        }
        if let Some(pts) = pts {
            let ms = pts.saturating_sub(self.origin_pts) / TICKS_PER_MS;
            writeln!(
                self.idx,
                "timestamp: {:02}:{:02}:{:02}:{:03}, filepos: {:09x}",
                ms / 3_600_000,
                ms / 60_000 % 60,
                ms / 1000 % 60,
                ms % 1000,
                self.sub_pos
            )?;
            self.entries += 1;
        }
        self.sub.write_all(&copy)?;
        self.sub_pos += PACK_SIZE as u64;
        Ok(true)
    }

    /// Flushes and returns both writers.
    pub fn finish(mut self) -> io::Result<(I, S)> {
        self.idx.flush()?;
        self.sub.flush()?;
        Ok((self.idx, self.sub))
    }
}
