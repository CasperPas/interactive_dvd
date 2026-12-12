//! Inputs ([`Event`]) and outputs ([`Action`]) of the interpreter.
//!
//! Cell positions (`start_offset`, resume offsets) are opaque `u32` values
//! in the runtime's own unit (for example milliseconds or sectors from the
//! cell start); the interpreter only stores and returns them.

use serde::Serialize;

/// Something the runtime or the user did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// Reset and run the first-play PGC.
    Start,
    /// The playing cell reached its end.
    CellEnd,
    /// The still being held ended (timeout or user skip).
    StillEnd,
    /// The navigation timer set by SetNVTMR ran out.
    NavTimerExpired,
    /// Select button `n` (pointer hover or number key).
    ButtonSelect(u8),
    /// Activate the selected button.
    ButtonActivate,
    Direction(Direction),
    MenuCall(MenuKind),
    /// Leave a menu and resume the title where the menu was called.
    Resume,
    NextChapter,
    PrevChapter,
    SetAngle(u8),
    /// Logical audio stream 0..7.
    SetAudio(u8),
    /// Raw SPRM 2 value: logical stream in the low 6 bits, display flag 0x40.
    SetSubpicture(u8),
    /// The playing cell's time entered the range of button set `n` (index
    /// into `Manifest::button_sets`), or with `None` left the range of every
    /// set of the cell (the highlight ended). Sent by a player runtime from
    /// cell-relative time; ignored outside cell playback, for a set of
    /// another cell and for the set already shown.
    ButtonSetChanged(Option<usize>),
    /// Time search: continue the current PGC at cell `cell` (1-based),
    /// `offset` into it (runtime unit). The first cell of an angle block
    /// plays the current angle's cell. Ignored in stills, with buttons on
    /// screen and when UOP 5 (time/chapter search) is prohibited, unless
    /// the runtime opted out of search prohibitions.
    TimeSearch {
        cell: u8,
        offset: u32,
    },
}

/// Arrow keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// Menus reachable by a menu key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuKind {
    Root,
    Title,
    Audio,
    Subpicture,
    Angle,
    Chapter,
}

impl MenuKind {
    /// Menu id as coded in PGC entries and JumpSS.
    pub fn menu_id(self) -> u8 {
        match self {
            MenuKind::Title => 2,
            MenuKind::Root => 3,
            MenuKind::Subpicture => 4,
            MenuKind::Audio => 5,
            MenuKind::Angle => 6,
            MenuKind::Chapter => 7,
        }
    }
}

/// What the runtime must do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Play timeline unit `cell_ref` from `start_offset`, then report `CellEnd`.
    PlayCell {
        cell_ref: String,
        start_offset: u32,
    },
    /// Hold the last frame, then report `StillEnd`.
    Still(StillTime),
    /// Show button set `set` (index into `Manifest::button_sets`) with
    /// button `selected` highlighted.
    ShowButtons {
        set: usize,
        selected: u8,
    },
    HideButtons,
    SelectStreams(StreamSelection),
    /// Playback ended.
    Stop,
}

/// Length of a still.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StillTime {
    Seconds(u8),
    Infinite,
}

/// Physical streams to play in the current domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StreamSelection {
    pub audio: Option<u8>,
    pub subpicture: Option<u8>,
    /// False in titles when SPRM 2's display flag is off (forced only).
    pub sub_visible: bool,
}
