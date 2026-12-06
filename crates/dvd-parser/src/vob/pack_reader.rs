//! 2048-byte program stream packs: pack header, system header and the PES
//! packets inside, with the substream id of private stream 1.
//!
//! A DVD pack is an MPEG-2 pack header (14 bytes plus stuffing), optionally a
//! system header, then one or more PES packets filling the 2048 bytes. Every
//! length read here is untrusted: a packet whose declared length runs past
//! the pack ends the iteration instead of panicking.

use serde::{Deserialize, Serialize};

/// Size of one DVD sector and of one program stream pack.
pub const PACK_SIZE: usize = 2048;

/// Stream ids of the PES packets met on DVDs.
pub const PRIVATE_STREAM_1: u8 = 0xBD;
pub const PADDING_STREAM: u8 = 0xBE;
pub const PRIVATE_STREAM_2: u8 = 0xBF;
const SYSTEM_HEADER: u8 = 0xBB;

/// One PES packet inside a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PesPacket<'a> {
    /// Byte offset of the packet start code inside the pack.
    pub offset: usize,
    /// Total packet length including the 6-byte start code and length field.
    pub total_len: usize,
    pub stream_id: u8,
    /// First payload byte of private stream 1 (audio or subpicture substream).
    pub substream: Option<u8>,
    /// Presentation time stamp (90 kHz), when the header carries one.
    pub pts: Option<u64>,
    /// Payload after the PES header and, for private stream 1, after the
    /// substream id byte.
    pub payload: &'a [u8],
}

impl PesPacket<'_> {
    /// What kind of elementary stream the packet belongs to.
    pub fn elementary_stream(&self) -> ElementaryStream {
        ElementaryStream::classify(self.stream_id, self.substream)
    }
}

/// Elementary streams of a DVD program stream; numbers are physical stream
/// numbers (0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "number")]
pub enum ElementaryStream {
    Video(u8),
    MpegAudio(u8),
    Ac3(u8),
    Dts(u8),
    Lpcm(u8),
    Subpicture(u8),
    Nav,
    Padding,
    Other(u16),
}

impl ElementaryStream {
    /// Maps a stream id (and private stream 1 substream id) to a stream.
    pub fn classify(stream_id: u8, substream: Option<u8>) -> Self {
        match (stream_id, substream) {
            (0xE0..=0xEF, _) => Self::Video(stream_id - 0xE0),
            (0xC0..=0xDF, _) => Self::MpegAudio(stream_id - 0xC0),
            (PRIVATE_STREAM_1, Some(s @ 0x20..=0x3F)) => Self::Subpicture(s - 0x20),
            (PRIVATE_STREAM_1, Some(s @ 0x80..=0x87)) => Self::Ac3(s - 0x80),
            (PRIVATE_STREAM_1, Some(s @ 0x88..=0x8F)) => Self::Dts(s - 0x88),
            (PRIVATE_STREAM_1, Some(s @ 0xA0..=0xA7)) => Self::Lpcm(s - 0xA0),
            (PRIVATE_STREAM_2, _) => Self::Nav,
            (PADDING_STREAM, _) => Self::Padding,
            (id, sub) => Self::Other(u16::from(id) << 8 | u16::from(sub.unwrap_or(0))),
        }
    }
}

/// True when `pack` starts with an MPEG-2 pack header.
pub fn is_mpeg2_pack(pack: &[u8]) -> bool {
    pack.len() >= 14 && pack[..4] == [0, 0, 1, 0xBA] && pack[4] & 0xC0 == 0x40
}

/// Iterates over the PES packets of `pack`; empty when it is not an MPEG-2 pack.
pub fn pes_packets(pack: &[u8]) -> PesPackets<'_> {
    let pos = if is_mpeg2_pack(pack) {
        14 + usize::from(pack[13] & 0x07)
    } else {
        pack.len()
    };
    PesPackets { pack, pos }
}

/// Iterator returned by [`pes_packets`].
#[derive(Debug, Clone)]
pub struct PesPackets<'a> {
    pack: &'a [u8],
    pos: usize,
}

impl<'a> Iterator for PesPackets<'a> {
    type Item = PesPacket<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let p = self.pack;
            let at = self.pos;
            if p.get(at..at + 3)? != [0, 0, 1] {
                self.pos = p.len();
                return None;
            }
            let stream_id = *p.get(at + 3)?;
            let len = usize::from(u16::from_be_bytes([*p.get(at + 4)?, *p.get(at + 5)?]));
            let body = p.get(at + 6..at + 6 + len).or_else(|| {
                self.pos = p.len();
                None
            })?;
            self.pos = at + 6 + len;
            if stream_id == SYSTEM_HEADER {
                continue;
            }
            return Some(parse_pes(at, stream_id, body));
        }
    }
}

/// Decodes the PES header of a packet whose body (after the length) is `body`.
fn parse_pes(offset: usize, stream_id: u8, body: &[u8]) -> PesPacket<'_> {
    let total_len = body.len() + 6;
    let plain = |payload| PesPacket {
        offset,
        total_len,
        stream_id,
        substream: None,
        pts: None,
        payload,
    };
    // Padding and private stream 2 carry no PES header extension.
    if stream_id == PADDING_STREAM || stream_id == PRIVATE_STREAM_2 || body.len() < 3 {
        return plain(body);
    }
    if body[0] & 0xC0 != 0x80 {
        return plain(&[]); // not an MPEG-2 PES header; nothing usable
    }
    let header_end = 3 + usize::from(body[2]);
    let pts = (body[1] & 0x80 != 0)
        .then(|| body.get(3..8).map(decode_timestamp))
        .flatten();
    let mut payload = body.get(header_end..).unwrap_or(&[]);
    let mut substream = None;
    if stream_id == PRIVATE_STREAM_1
        && let Some((&id, rest)) = payload.split_first()
    {
        substream = Some(id);
        payload = rest;
    }
    PesPacket {
        substream,
        pts,
        payload,
        ..plain(&[])
    }
}

/// Decodes a 33-bit PTS/DTS from its 5-byte marker-bit layout.
fn decode_timestamp(b: &[u8]) -> u64 {
    (u64::from(b[0] >> 1) & 0x07) << 30
        | u64::from(b[1]) << 22
        | u64::from(b[2] >> 1) << 15
        | u64::from(b[3]) << 7
        | u64::from(b[4] >> 1)
}

/// Turns the packet at `offset` (total length `total_len`) of `pack` into a
/// padding packet of the same size, so sector counts and offsets stay intact.
pub fn pad_out_packet(pack: &mut [u8], offset: usize, total_len: usize) {
    if total_len < 6 || offset + total_len > pack.len() {
        return;
    }
    pack[offset + 3] = PADDING_STREAM;
    pack[offset + 6..offset + total_len].fill(0xFF);
}
