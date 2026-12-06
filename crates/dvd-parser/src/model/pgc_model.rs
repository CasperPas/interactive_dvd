//! Program chain (PGC) types and the tables that group PGCs.

use serde::{Serialize, Serializer};

use crate::ifo::bcd_time::BcdTime;

/// PGCI_UT: menu PGCs grouped by menu language.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MenuPgcTable {
    pub language_units: Vec<MenuLanguageUnit>,
}

/// The menu PGCs of one language.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MenuLanguageUnit {
    /// Two-letter ISO 639 code as stored (non-ASCII bytes replaced).
    pub language: String,
    pub language_extension: u8,
    /// Bit flags of the menus present (0x80 root/title, 0x40 subpicture, ...).
    pub menu_existence: u8,
    /// Menu PGC number `n` is `pgcs[n - 1]`.
    pub pgcs: Vec<PgcEntry>,
}

/// A search-pointer entry plus the PGC it points to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PgcEntry {
    /// Raw entry byte: bit 7 = entry PGC, low bits = title number or menu id.
    pub entry_id: u8,
    pub kind: PgcKind,
    pub parental_mask: u16,
    /// Byte offset of the PGC inside its table; equal offsets mean a shared PGC.
    pub table_offset: u32,
    pub pgc: Pgc,
}

/// What a PGC search pointer says about its PGC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum PgcKind {
    /// A title-domain PGC; `entry` marks the first PGC of title `vts_title_number`.
    Title { entry: bool, vts_title_number: u8 },
    /// A menu-domain PGC; `entry` marks the entry PGC of `menu`.
    Menu { entry: bool, menu: MenuType },
}

/// Menu identifiers carried by entry PGCs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuType {
    Title,
    Root,
    Subpicture,
    Audio,
    Angle,
    Chapter,
    /// Any other value (0 on non-entry PGCs).
    Other(u8),
}

impl MenuType {
    /// Maps the low four bits of a menu PGC entry byte.
    pub fn from_id(id: u8) -> Self {
        match id {
            2 => MenuType::Title,
            3 => MenuType::Root,
            4 => MenuType::Subpicture,
            5 => MenuType::Audio,
            6 => MenuType::Angle,
            7 => MenuType::Chapter,
            other => MenuType::Other(other),
        }
    }
}

/// One program chain.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pgc {
    pub program_count: u8,
    pub cell_count: u8,
    pub playback_time: BcdTime,
    /// Prohibited user operations bit mask (UOP 0..24).
    pub prohibited_user_ops: u32,
    /// Audio stream control for logical audio streams 0..7.
    pub audio_control: Vec<AudioStreamControl>,
    /// Subpicture stream control for logical streams 0..31.
    pub subpicture_control: Vec<SubpictureStreamControl>,
    pub next_pgc: u16,
    pub prev_pgc: u16,
    pub goup_pgc: u16,
    /// PGC still time in seconds; 255 means infinite.
    pub still_time: u8,
    pub playback_mode: PlaybackMode,
    /// Sixteen YCrCb colours used by the subpictures.
    pub palette: Vec<PaletteEntry>,
    pub commands: CommandTable,
    /// `program_map[p - 1]` is the first cell number of program `p`.
    pub program_map: Vec<u8>,
    pub cells: Vec<CellPlayback>,
    /// `cell_positions[c - 1]` is the (VOB ID, Cell ID) of cell `c`.
    pub cell_positions: Vec<CellPosition>,
}

/// Logical-to-physical mapping of one audio stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AudioStreamControl {
    pub available: bool,
    pub stream_number: u8,
}

/// Logical-to-physical mapping of one subpicture stream, per display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SubpictureStreamControl {
    pub available: bool,
    pub four_by_three: u8,
    pub wide: u8,
    pub letterbox: u8,
    pub pan_scan: u8,
}

/// Order in which a PGC plays its programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "mode")]
pub enum PlaybackMode {
    Sequential,
    Random { program_count: u8 },
    Shuffle { program_count: u8 },
}

/// One palette colour (Y, Cr, Cb).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PaletteEntry {
    pub y: u8,
    pub cr: u8,
    pub cb: u8,
}

/// Pre-, post- and cell commands of a PGC, kept as raw bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CommandTable {
    pub pre: Vec<Command>,
    pub post: Vec<Command>,
    pub cell: Vec<Command>,
}

/// One raw 8-byte navigation command; serialised as 16 hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command(pub [u8; 8]);

impl std::fmt::Display for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl Serialize for Command {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Position of a cell inside an angle block or ordinary run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockMode {
    NotInBlock,
    First,
    InBlock,
    Last,
}

/// Kind of block a cell belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockType {
    None,
    Angle,
    Reserved(u8),
}

/// One entry of the cell playback information table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CellPlayback {
    pub block_mode: BlockMode,
    pub block_type: BlockType,
    pub seamless_play: bool,
    pub interleaved: bool,
    pub stc_discontinuity: bool,
    pub seamless_angle: bool,
    /// Still after every VOBU of the cell.
    pub vobu_still: bool,
    pub restricted: bool,
    pub cell_type: u8,
    /// Cell still time in seconds; 255 means infinite.
    pub still_time: u8,
    /// 1-based index into the PGC's cell commands; 0 means none.
    pub command_number: u8,
    pub playback_time: BcdTime,
    pub first_sector: u32,
    pub first_ilvu_end_sector: u32,
    pub last_vobu_start_sector: u32,
    pub last_sector: u32,
}

/// One entry of the cell position information table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CellPosition {
    pub vob_id: u16,
    pub cell_id: u8,
}
