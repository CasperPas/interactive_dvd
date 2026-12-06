//! Time-ranged button sets (from the PCI highlight information of NAV packs).

use serde::{Deserialize, Serialize};

use crate::vm::VmCommand;

/// The buttons valid over `[from, to)` of one cell, relative to the cell
/// start, in the manifest's timeline unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ButtonSet {
    /// Timeline unit key of the cell.
    #[serde(rename = "ref")]
    pub cell_ref: String,
    pub from: f64,
    pub to: f64,
    /// Base subpicture image in `overlays.zip`; filled at pack time.
    #[serde(default)]
    pub base: Option<String>,
    /// Button selected when the set appears (0: keep SPRM 8).
    pub forced_select: u8,
    /// Button activated as soon as the set appears (0: none).
    pub forced_action: u8,
    /// Buttons in order: button number `n` is `buttons[n - 1]`.
    pub buttons: Vec<Button>,
}

/// One menu button.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Button {
    /// Button number (1-based).
    pub id: u8,
    /// `[x0, y0, x1, y1]` in storage pixels, inclusive.
    pub rect: [u16; 4],
    /// Selecting the button activates it at once.
    pub auto_action: bool,
    pub nav: ButtonNav,
    #[serde(default)]
    pub select: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    pub cmd: VmCommand,
}

/// Target button numbers of the four arrow keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonNav {
    pub up: u8,
    pub down: u8,
    pub left: u8,
    pub right: u8,
}
