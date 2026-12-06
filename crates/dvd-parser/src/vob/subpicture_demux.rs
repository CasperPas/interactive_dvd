//! Reassembles subpicture units (SPUs) from private stream 1 packets.
//!
//! An SPU starts in a PES packet carrying a PTS; its first two bytes give
//! the unit size, and following packets of the same substream append data
//! until that size is reached. A unit cut short by the next PTS-bearing
//! packet is dropped and counted.

use super::pack_reader::{ElementaryStream, PesPacket};

/// One complete subpicture unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpuPacket {
    /// Physical subpicture stream (0..=31).
    pub stream: u8,
    /// Presentation time (90 kHz).
    pub pts: u64,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
struct Partial {
    pts: u64,
    size: usize,
    data: Vec<u8>,
}

/// Reassembly state for all 32 subpicture streams.
#[derive(Debug, Clone, Default)]
pub struct SpuAssembler {
    partial: Vec<Option<Partial>>,
    /// Units dropped because they were incomplete or declared a size below 4.
    pub dropped: u32,
}

impl SpuAssembler {
    pub fn new() -> Self {
        Self {
            partial: vec![None; 32],
            dropped: 0,
        }
    }

    /// Feeds one PES packet; returns the unit it completed, if any.
    /// Packets of other streams are ignored.
    pub fn push(&mut self, pes: &PesPacket<'_>) -> Option<SpuPacket> {
        let ElementaryStream::Subpicture(stream) = pes.elementary_stream() else {
            return None;
        };
        let slot = self.partial.get_mut(usize::from(stream))?;
        if let Some(pts) = pes.pts {
            if slot.take().is_some() {
                self.dropped += 1;
            }
            let size = match pes.payload {
                [hi, lo, ..] => usize::from(u16::from_be_bytes([*hi, *lo])),
                _ => 0,
            };
            if size < 4 {
                self.dropped += 1;
                return None;
            }
            *slot = Some(Partial {
                pts,
                size,
                data: Vec::with_capacity(size),
            });
        }
        let part = slot.as_mut()?;
        let take = (part.size - part.data.len()).min(pes.payload.len());
        part.data.extend_from_slice(&pes.payload[..take]);
        if part.data.len() < part.size {
            return None;
        }
        let done = slot.take()?;
        Some(SpuPacket {
            stream,
            pts: done.pts,
            data: done.data,
        })
    }
}
