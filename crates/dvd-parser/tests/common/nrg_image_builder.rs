//! Builds small Nero NRG images in memory for source tests.
//!
//! Encoded from the published NRG layout (footer + chunk chain + DAO
//! track entries) and the decoded sample file in plan
//! `261212-0452-nrg-disc-image-support` — never from the parser's own
//! constants. The data track wraps an ISO image from
//! `iso_image_builder` sector by sector in one stored layout; optional
//! dummy audio tracks precede it so disc-absolute LBAs shift by a base.

const SECTOR: usize = 2048;
/// Stored bytes per dummy audio sector (raw 2352 + 96 subchannel).
const AUDIO_SECTOR_SIZE: usize = 2448;
/// Nero mode codes as seen in the decoded sample (parser ignores them).
const AUDIO_MODE: u16 = 0x1000;
const DATA_MODE: u16 = 0x0F00;
/// File pregap stored before the first track's index 1 (150 sectors).
const FIRST_PREGAP: u32 = 150;
const SYNC: [u8; 12] = [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0];

/// How ISO sectors are stored inside the NRG data track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectorLayout {
    /// 2048-byte cooked Mode 1 sectors (a Nero DVD image).
    Cooked2048,
    /// 2352-byte raw Mode 1 (sync + header + payload + ECC filler).
    Mode1Raw2352,
    /// 2352-byte raw Mode 2 Form 1 (subheader, payload at +24).
    Mode2Form1Raw2352,
    /// 2352-byte raw Mode 2 Form 2 (2324-byte payloads; must be rejected).
    Mode2Form2Raw2352,
    /// 2448-byte raw Mode 1 plus 96 subchannel filler (the sample's CD).
    Mode1Raw2448,
    /// 2336-byte Mode 2 Form 1 without sync/header (payload at +8).
    Form1SubHeader2336,
}

impl SectorLayout {
    pub fn stored_size(self) -> usize {
        match self {
            Self::Cooked2048 => 2048,
            Self::Mode1Raw2352 | Self::Mode2Form1Raw2352 | Self::Mode2Form2Raw2352 => 2352,
            Self::Mode1Raw2448 => 2448,
            Self::Form1SubHeader2336 => 2336,
        }
    }

    fn filler(&self, sector: usize, index: usize) -> u8 {
        ((sector * 37 + index * 11 + 5) % 251) as u8
    }

    fn wrap(self, payload: &[u8], sector: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.stored_size());
        let fill = |out: &mut Vec<u8>, count: usize| {
            let start = out.len();
            out.extend((0..count).map(|i| self.filler(sector, start + i)));
        };
        match self {
            Self::Cooked2048 => out.extend_from_slice(payload),
            Self::Mode1Raw2352 | Self::Mode1Raw2448 => {
                out.extend_from_slice(&SYNC);
                out.extend_from_slice(&[0, 0, 0, 1]);
                out.extend_from_slice(payload);
                fill(&mut out, 288);
                if self.stored_size() == 2448 {
                    fill(&mut out, 96);
                }
            }
            Self::Mode2Form1Raw2352 => {
                out.extend_from_slice(&SYNC);
                out.extend_from_slice(&[0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
                out.extend_from_slice(payload);
                fill(&mut out, 280);
            }
            Self::Mode2Form2Raw2352 => {
                out.extend_from_slice(&SYNC);
                out.extend_from_slice(&[0, 0, 0, 2, 0, 0, 0x20, 0, 0, 0, 0, 0]);
                out.extend_from_slice(payload);
                fill(&mut out, 276);
                fill(&mut out, 4);
            }
            Self::Form1SubHeader2336 => {
                out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
                out.extend_from_slice(payload);
                fill(&mut out, 280);
            }
        }
        assert_eq!(out.len(), self.stored_size(), "wrapped sector size");
        out
    }
}

/// What to build; see `SectorLayout` and the plan's phase 2.
#[derive(Debug, Clone)]
pub struct NrgSpec {
    pub layout: SectorLayout,
    /// Dummy audio tracks before the data track: sectors per track.
    pub audio_sectors: Vec<u32>,
    /// Extra file pregap sectors before the data track's index 1.
    pub pregap: u32,
    /// NER5/DAOX (true) or old NERO/DAOI (false).
    pub version2: bool,
    /// Emit ETN2/ETNF chunks instead of CUEX/DAOX (TAO; must be rejected).
    pub tao: bool,
    /// Lie in the DAO entry about the stored sector size.
    pub sector_size_override: Option<u16>,
}

impl Default for NrgSpec {
    fn default() -> Self {
        Self {
            layout: SectorLayout::Cooked2048,
            audio_sectors: Vec::new(),
            pregap: 0,
            version2: true,
            tao: false,
            sector_size_override: None,
        }
    }
}

struct TrackRec {
    number: u32,
    data: bool,
    sector_size: u16,
    mode: u16,
    index0_offset: u64,
    index1_offset: u64,
    end_offset: u64,
    index0_lba: i64,
    index1_lba: u64,
}

fn bcd(number: u32) -> u8 {
    (((number / 10) % 16) << 4 | (number % 10)) as u8
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) -> u64 {
    let start = out.len() as u64;
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
    start
}

/// Adds `base` to every extent LBA in a builder ISO image (PVD root
/// record + root and VIDEO_TS directory records; layout per
/// `iso_image_builder`: PVD 16, root 18, VIDEO_TS 19).
fn shift_extents(iso: &mut [u8], base: u32) {
    fn patch_record(iso: &mut [u8], at: usize, base: u32) {
        let len = iso[at] as usize;
        if len < 34 {
            return;
        }
        for (range, to_be) in [(at + 2..at + 6, false), (at + 6..at + 10, true)] {
            let value = if to_be {
                u32::from_be_bytes(iso[range.clone()].try_into().unwrap())
            } else {
                u32::from_le_bytes(iso[range.clone()].try_into().unwrap())
            };
            let shifted = value + base;
            iso[range].copy_from_slice(&if to_be { shifted.to_be_bytes() } else { shifted.to_le_bytes() });
        }
    }
    fn patch_dir(iso: &mut [u8], sector: usize, base: u32) {
        let mut at = sector * SECTOR;
        loop {
            let len = iso[at] as usize;
            if len == 0 {
                break;
            }
            patch_record(iso, at, base);
            at += len;
        }
    }
    patch_record(iso, 16 * SECTOR + 156, base);
    patch_dir(iso, 18, base);
    patch_dir(iso, 19, base);
}

/// Wraps `iso` (from `iso_with_video_ts`) as the data track of an NRG.
pub fn nrg_from_iso(iso: &[u8], spec: &NrgSpec) -> Vec<u8> {
    build(iso, spec, true)
}

/// An NRG with only audio tracks (no data track).
pub fn nrg_audio_only(spec: &NrgSpec) -> Vec<u8> {
    build(&[], spec, false)
}

fn build(iso: &[u8], spec: &NrgSpec, with_data: bool) -> Vec<u8> {
    assert!(iso.is_empty() || iso.len() % SECTOR == 0);
    let stored = spec.layout.stored_size();
    let disc_base: u32 = spec.audio_sectors.iter().sum();
    let mut patched = iso.to_vec();
    if disc_base > 0 && with_data {
        shift_extents(&mut patched, disc_base);
    }

    let mut out: Vec<u8> = Vec::new();
    let mut sessions: Vec<Vec<TrackRec>> = Vec::new();
    let mut track_number = 0u32;
    let mut disc_cursor: u64 = 0;
    let push_track = |out: &mut Vec<u8>, data: bool, size: usize, mode: u16,
                          file_pregap: u32, sector_count: u32,
                          sessions: &mut Vec<Vec<TrackRec>>,
                          track_number: &mut u32, disc_cursor: &mut u64| {
        *track_number += 1;
        let index0_offset = out.len() as u64;
        out.resize(out.len() + file_pregap as usize * size, 0);
        let index0_lba = if *track_number == 1 {
            -150
        } else {
            disc_cursor.saturating_sub(file_pregap as u64) as i64
        };
        let index1_offset = out.len() as u64;
        let index1_lba = *disc_cursor;
        for sector in 0..sector_count as usize {
            if data {
                let payload = &patched[sector * SECTOR..(sector + 1) * SECTOR];
                out.extend(spec.layout.wrap(payload, sector));
            } else {
                out.extend((0..size).map(|i| ((sector * 13 + i) % 251) as u8));
            }
        }
        *disc_cursor += u64::from(sector_count);
        sessions.last_mut().expect("session").push(TrackRec {
            number: *track_number,
            data,
            sector_size: spec.sector_size_override.filter(|_| data).unwrap_or(size as u16),
            mode,
            index0_offset,
            index1_offset,
            end_offset: out.len() as u64,
            index0_lba,
            index1_lba,
        });
    };

    if !spec.audio_sectors.is_empty() || !with_data {
        sessions.push(Vec::new());
        for (i, &count) in spec.audio_sectors.iter().enumerate() {
            let pregap = if i == 0 { FIRST_PREGAP } else { 0 };
            push_track(&mut out, false, AUDIO_SECTOR_SIZE, AUDIO_MODE, pregap, count,
                       &mut sessions, &mut track_number, &mut disc_cursor);
        }
        if !with_data && spec.audio_sectors.is_empty() {
            // Audio-only with no explicit tracks: one dummy track.
            push_track(&mut out, false, AUDIO_SECTOR_SIZE, AUDIO_MODE, FIRST_PREGAP, 4,
                       &mut sessions, &mut track_number, &mut disc_cursor);
        }
    }
    if with_data {
        sessions.push(Vec::new());
        let pregap = if spec.audio_sectors.is_empty() { FIRST_PREGAP } else { spec.pregap };
        let sectors = (patched.len() / SECTOR) as u32;
        push_track(&mut out, true, stored, DATA_MODE, pregap, sectors,
                   &mut sessions, &mut track_number, &mut disc_cursor);
    }

    let first_chunk = out.len() as u64;
    let (cue_id, dao_id, entry_len): (&[u8; 4], &[u8; 4], u32) = if spec.version2 {
        (b"CUEX", b"DAOX", 42)
    } else {
        (b"CUES", b"DAOI", 30)
    };
    for session in &sessions {
        if spec.tao {
            let mut body = vec![0u8; (if spec.version2 { 32 } else { 20 }) * session.len()];
            let _ = &mut body;
            chunk(&mut out, if spec.version2 { b"ETN2" } else { b"ETNF" }, &body);
            continue;
        }
        let mut cue = Vec::new();
        for track in session {
            let control = if track.data { 0x41 } else { 0x01 };
            for (index_bcd, lba) in [(0u8, track.index0_lba), (1u8, track.index1_lba as i64)] {
                cue.push(control);
                cue.push(bcd(track.number));
                cue.push(index_bcd);
                cue.push(0);
                cue.extend_from_slice(&(lba as i32).to_be_bytes());
            }
        }
        chunk(&mut out, cue_id, &cue);
        let dao_len = 22 + entry_len as usize * session.len();
        let mut dao = Vec::with_capacity(dao_len);
        dao.extend_from_slice(&(dao_len as u32).to_be_bytes());
        dao.extend_from_slice(&[0u8; 14]);
        dao.extend_from_slice(&0u16.to_be_bytes());
        dao.push(session.first().map(|t| t.number as u8).unwrap_or(0));
        dao.push(session.last().map(|t| t.number as u8).unwrap_or(0));
        for track in session {
            dao.extend_from_slice(&[0u8; 12]);
            dao.extend_from_slice(&track.sector_size.to_be_bytes());
            dao.extend_from_slice(&track.mode.to_be_bytes());
            dao.extend_from_slice(&1u16.to_be_bytes());
            for offset in [track.index0_offset, track.index1_offset, track.end_offset] {
                if spec.version2 {
                    dao.extend_from_slice(&offset.to_be_bytes());
                } else {
                    dao.extend_from_slice(&(offset as u32).to_be_bytes());
                }
            }
        }
        chunk(&mut out, dao_id, &dao);
    }
    if !spec.tao {
        for session in &sessions {
            chunk(&mut out, b"SINF", &(session.len() as u32).to_be_bytes());
        }
    }
    chunk(&mut out, b"MTYP", &1u32.to_be_bytes());
    chunk(&mut out, b"END!", &[]);
    if spec.version2 {
        out.extend_from_slice(b"NER5");
        out.extend_from_slice(&first_chunk.to_be_bytes());
    } else {
        out.extend_from_slice(b"NERO");
        out.extend_from_slice(&(first_chunk as u32).to_be_bytes());
    }
    out
}
