//! Disc titles and their chapters (parts of title).

use serde::{Deserialize, Serialize};

/// One disc title (TT_SRPT entry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Title {
    /// Disc title number (SPRM 4).
    pub ttn: u8,
    pub vts: u8,
    /// Title number inside its title set (SPRM 5).
    pub vts_ttn: u8,
    pub angles: u8,
    /// Chapters in order: `ptt[n - 1]` is part of title `n`.
    pub ptt: Vec<PartOfTitle>,
    /// Left out of the pack by a structure option: no PGCs, no chapters.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
}

/// A chapter: a program of a title PGC. The chapter starts at the first cell
/// of that program, never at a cell index of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartOfTitle {
    /// Manifest key of the PGC.
    pub pgc: String,
    pub pg: u16,
}
