//! NAV pack detection: locate the PCI and DSI packets of a 2048-byte pack.
//!
//! A NAV pack is an MPEG-2 pack header, a system header, then two private
//! stream 2 PES packets: PCI (substream 0x00) and DSI (substream 0x01).

/// Payloads of one NAV pack, without their substream id byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavPack<'a> {
    pub pci: &'a [u8],
    pub dsi: &'a [u8],
}

const PACK_START: [u8; 4] = [0, 0, 1, 0xBA];
const SYSTEM_HEADER: [u8; 4] = [0, 0, 1, 0xBB];
const PRIVATE_STREAM_2: [u8; 4] = [0, 0, 1, 0xBF];

/// Splits `pack` into PCI and DSI, or `None` when it is not a NAV pack.
pub fn split_nav_pack(pack: &[u8]) -> Option<NavPack<'_>> {
    if pack.get(..4)? != PACK_START || pack.get(4)? & 0xC0 != 0x40 {
        return None; // not an MPEG-2 pack header
    }
    let stuffing = usize::from(pack.get(13)? & 0x07);
    let mut pos = 14 + stuffing;
    if pack.get(pos..pos + 4)? != SYSTEM_HEADER {
        return None;
    }
    pos += 6 + usize::from(u16::from_be_bytes([
        *pack.get(pos + 4)?,
        *pack.get(pos + 5)?,
    ]));
    let (pci, next) = private_stream_2(pack, pos, 0x00)?;
    let (dsi, _) = private_stream_2(pack, next, 0x01)?;
    Some(NavPack { pci, dsi })
}

/// Reads a private stream 2 packet at `pos` whose first payload byte is
/// `substream`; returns the rest of the payload and the next position.
fn private_stream_2(pack: &[u8], pos: usize, substream: u8) -> Option<(&[u8], usize)> {
    if pack.get(pos..pos + 4)? != PRIVATE_STREAM_2 {
        return None;
    }
    let len = usize::from(u16::from_be_bytes([
        *pack.get(pos + 4)?,
        *pack.get(pos + 5)?,
    ]));
    let payload = pack.get(pos + 6..pos + 6 + len)?;
    let (&id, data) = payload.split_first()?;
    (id == substream).then_some((data, pos + 6 + len))
}
