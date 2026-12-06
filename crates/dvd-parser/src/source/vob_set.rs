//! A logical VOB set: the files whose sectors share one address space.
//!
//! Sector addresses in the IFO tables (cell addresses, VOBU map) are relative
//! to the start of a set. A title set's titles span `VTS_nn_1.VOB` to
//! `VTS_nn_9.VOB` laid end to end; its menus live alone in `VTS_nn_0.VOB`;
//! the video manager menus live in `VIDEO_TS.VOB`.

use serde::Serialize;

use super::DvdSource;
use crate::error::{ParseError, Result};
use crate::ifo::byte_reader::SECTOR_SIZE;

/// Which logical VOB set to address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VobSetKind {
    /// `VIDEO_TS.VOB`: video manager menus.
    VmgMenu,
    /// `VTS_nn_0.VOB`: menus of title set `nn`.
    VtsMenu(u8),
    /// `VTS_nn_1.VOB` .. `VTS_nn_9.VOB`: titles of title set `nn`.
    VtsTitle(u8),
}

impl VobSetKind {
    /// File names that make up this set, in address order. Title sets list
    /// all nine possible parts; missing trailing parts are skipped on open.
    pub fn file_names(self) -> Vec<String> {
        match self {
            VobSetKind::VmgMenu => vec!["VIDEO_TS.VOB".to_owned()],
            VobSetKind::VtsMenu(n) => vec![format!("VTS_{n:02}_0.VOB")],
            VobSetKind::VtsTitle(n) => (1..=9).map(|p| format!("VTS_{n:02}_{p}.VOB")).collect(),
        }
    }
}

/// One file of a set and the sectors it covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VobPart {
    pub file: String,
    /// First sector of this file within the set.
    pub first_sector: u32,
    pub sector_count: u32,
}

/// The files of one logical VOB set and their sector ranges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VobSet {
    pub kind: VobSetKind,
    pub parts: Vec<VobPart>,
}

impl VobSet {
    /// Looks up the files of `kind` in `source`. Title parts must be
    /// consecutive: the set ends at the first missing part. A set with no
    /// file at all is valid and empty (a title set without menus, for example).
    pub fn open<S: DvdSource + ?Sized>(source: &S, kind: VobSetKind) -> Result<Self> {
        let mut parts = Vec::new();
        let mut next_sector: u32 = 0;
        for file in kind.file_names() {
            if !source.has_file(&file) {
                break;
            }
            let size = source.file_size(&file)?;
            let sector_count = u32::try_from(size / SECTOR_SIZE as u64)
                .map_err(|_| ParseError::invalid(&file, 0, "VOB file too large"))?;
            parts.push(VobPart {
                file,
                first_sector: next_sector,
                sector_count,
            });
            next_sector = next_sector
                .checked_add(sector_count)
                .ok_or_else(|| ParseError::invalid("VOB set", 0, "sector count overflow"))?;
        }
        Ok(Self { kind, parts })
    }

    /// Total number of sectors in the set.
    pub fn total_sectors(&self) -> u32 {
        self.parts
            .last()
            .map_or(0, |p| p.first_sector + p.sector_count)
    }

    /// Reads whole sectors starting at set-relative `first_sector`; reads may
    /// cross from one file into the next. `buf.len()` must be a multiple of 2048.
    pub fn read_sectors<S: DvdSource + ?Sized>(
        &self,
        source: &S,
        first_sector: u32,
        buf: &mut [u8],
    ) -> Result<()> {
        if !buf.len().is_multiple_of(SECTOR_SIZE) {
            return Err(ParseError::invalid(
                "VOB set",
                u64::from(first_sector),
                "buffer is not a whole number of sectors",
            ));
        }
        let mut sector = u64::from(first_sector);
        let mut done = 0usize;
        while done < buf.len() {
            let part = self.part_containing(sector).ok_or_else(|| {
                ParseError::invalid(
                    "VOB set",
                    sector * SECTOR_SIZE as u64,
                    format!(
                        "sector {sector} lies outside the set ({} sectors)",
                        self.total_sectors()
                    ),
                )
            })?;
            // Read as much as this file holds in one call, then move to the next file.
            let part_end = u64::from(part.first_sector) + u64::from(part.sector_count);
            let remaining = ((buf.len() - done) / SECTOR_SIZE) as u64;
            let take = (part_end - sector).min(remaining) as usize * SECTOR_SIZE;
            let offset = (sector - u64::from(part.first_sector)) * SECTOR_SIZE as u64;
            source.read_at(&part.file, offset, &mut buf[done..done + take])?;
            done += take;
            sector += (take / SECTOR_SIZE) as u64;
        }
        Ok(())
    }

    /// The part whose sector range contains set-relative `sector`.
    fn part_containing(&self, sector: u64) -> Option<&VobPart> {
        self.parts.iter().find(|p| {
            let start = u64::from(p.first_sector);
            sector >= start && sector < start + u64::from(p.sector_count)
        })
    }
}
