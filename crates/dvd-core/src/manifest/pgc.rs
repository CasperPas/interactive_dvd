//! Program chains as stored in the manifest.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::vm::VmCommand;

/// One program chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pgc {
    /// PGC number inside its table (menu PGCs: inside their language unit).
    pub number: u16,
    /// Domain id: `fp`, `vmgm`, `vts<n>m` or `vts<n>t`.
    pub domain: String,
    /// Set when the search pointer marks this PGC as an entry PGC.
    pub entry: Option<PgcEntry>,
    /// Parental mask from the search pointer (0: no parental block).
    pub parental_mask: u16,
    pub playback_mode: PlaybackMode,
    /// Manifest keys of the linked PGCs (same table), `None` when 0.
    pub next: Option<String>,
    pub prev: Option<String>,
    pub goup: Option<String>,
    /// PGC still time in seconds; 255 means infinite.
    pub still_time: u8,
    /// Prohibited user operations; bit `n` is UOP `n`.
    pub uops: u32,
    /// Logical audio stream -> physical stream number (available ones only).
    pub audio_map: BTreeMap<u8, u8>,
    /// Logical subpicture stream -> physical stream per display mode.
    pub subpicture_map: BTreeMap<u8, SubpictureMapping>,
    /// Sixteen colours as `YYCrCb` hex.
    pub palette: Vec<String>,
    /// `programs[p - 1]` is the first cell number of program `p`.
    pub programs: Vec<u8>,
    pub pre: Vec<VmCommand>,
    pub post: Vec<VmCommand>,
    pub cell_cmds: Vec<VmCommand>,
    pub cells: Vec<Cell>,
}

/// What an entry PGC is the entry of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PgcEntry {
    /// First PGC of VTS title `vts_ttn`.
    Title(u8),
    /// Entry PGC of a menu (menu id as in JumpSS: 2 title, 3 root, 4
    /// subpicture, 5 audio, 6 angle, 7 chapter).
    Menu(u8),
}

/// Program playback order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMode {
    Sequential,
    /// `n` programs picked at random, repeats allowed.
    Random(u8),
    /// `n` programs picked at random, no repeats.
    Shuffle(u8),
}

/// Physical subpicture stream per display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubpictureMapping {
    #[serde(rename = "4:3")]
    pub four_by_three: u8,
    pub wide: u8,
    pub letterbox: u8,
    pub panscan: u8,
}

/// One cell of a PGC: a reference to one timeline unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    /// Timeline unit key, `<domain>/v<VOB ID>c<Cell ID>`.
    #[serde(rename = "ref")]
    pub cell_ref: String,
    /// Cell still time in seconds; 255 means infinite.
    pub still_time: u8,
    /// 1-based cell command number; 0 means none.
    pub cmd: u8,
    pub block_mode: BlockMode,
    pub block_type: BlockType,
}

/// Position of a cell in a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockMode {
    Normal,
    First,
    InBlock,
    Last,
}

/// Kind of block; an angle block's cells are the angles, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockType {
    None,
    Angle,
    /// Reserved block type value; played as a normal cell.
    Reserved,
}
