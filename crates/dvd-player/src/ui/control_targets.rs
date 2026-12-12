//! Names and screen rectangles of the clickable on-screen controls of the
//! last frame. Scripts click a control by name; the click is then injected
//! as real pointer input at its centre, so it goes through egui exactly as
//! a mouse click would.

use std::collections::BTreeMap;

use eframe::egui::{Rect, Response};

/// Control names (stable; used by scripts and logs).
pub mod names {
    pub const PLAY_PAUSE: &str = "play-pause";
    pub const PREV_CHAPTER: &str = "prev-chapter";
    pub const NEXT_CHAPTER: &str = "next-chapter";
    pub const MUTE: &str = "mute";
    pub const VOLUME: &str = "volume";
    pub const SEEK_BAR: &str = "seek-bar";
    pub const SEEK_SCOPE: &str = "seek-scope";
    pub const FULLSCREEN: &str = "fullscreen";
    pub const ROOT_MENU: &str = "root-menu";
    pub const TITLE_MENU: &str = "title-menu";
    pub const AUDIO_MENU: &str = "audio-menu";
    pub const SUBTITLE_MENU: &str = "subtitle-menu";
    pub const ANGLE_MENU: &str = "angle-menu";
    pub const MINIMIZE: &str = "minimize";
    pub const MAXIMIZE: &str = "maximize";
    pub const CLOSE: &str = "close";
    pub const OPEN: &str = "open";
}

/// Control rectangles recorded while drawing one frame.
#[derive(Debug, Clone, Default)]
pub struct ControlTargets {
    rects: BTreeMap<String, Rect>,
}

impl ControlTargets {
    pub fn clear(&mut self) {
        self.rects.clear();
    }

    /// Records an interactive control under `name`.
    pub fn record(&mut self, name: impl Into<String>, response: &Response) {
        if response.enabled() {
            self.rects.insert(name.into(), response.rect);
        }
    }

    pub fn get(&self, name: &str) -> Option<Rect> {
        self.rects.get(name).copied()
    }

    /// Names on screen (for an error message).
    pub fn names(&self) -> Vec<&str> {
        self.rects.keys().map(String::as_str).collect()
    }
}
