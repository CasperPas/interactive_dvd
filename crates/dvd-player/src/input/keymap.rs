//! Keys to player commands.
//!
//! | Key | Interactive file | Plain file |
//! |---|---|---|
//! | Space | pause / play (while a cell plays) | pause / play |
//! | Arrows | move the button highlight when buttons are shown, else seek (left/right 5 s, up/down 60 s) | seek |
//! | Enter | activate the highlighted button (also leaves a still) | - |
//! | 1..9 | select button n | - |
//! | M / T | root menu / title menu | - |
//! | Backspace | resume the title from a menu | - |
//! | PageDown, N / PageUp, P | next / previous chapter | same |
//! | C | seek range: whole title / current chapter | - |
//! | A / S / G | cycle audio / subtitles / angle | audio / subtitles |
//! | O | open a file | same |
//! | F | fullscreen | same |
//! | H | show or hide the controls | same |
//! | Q | quit | same |
//!
//! The on-screen controls, scrolling and the window's caption buttons issue
//! the same commands, plus the volume, track and window ones below.

use dvd_core::vm::{Direction, Event, MenuKind};
use eframe::egui::Key;

pub use crate::dvd::track_selector::TrackKind;

/// What a key (or HUD control) asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerCommand {
    TogglePause,
    SeekBy(f64),
    /// Seek to this many seconds into the PGC (interactive) or file (plain).
    SeekTo(f64),
    Activate,
    /// A navigation event for the VM.
    Vm(Event),
    NextChapter,
    PrevChapter,
    /// Toggle the seek range between the whole title (PGC) and the
    /// current chapter (program); remembered.
    CycleSeekScope,
    CycleAudio,
    CycleSubtitle,
    CycleAngle,
    /// Volume in percent (0..=100).
    SetVolume(f64),
    /// Volume change in percentage points.
    VolumeBy(f64),
    ToggleMute,
    /// Plain files: select mpv track `id` of a kind (`None`: off).
    SelectTrack(TrackKind, Option<i64>),
    Open,
    ToggleFullscreen,
    ToggleHud,
    Minimize,
    ToggleMaximize,
    Quit,
}

/// Input context deciding what the arrows do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyContext {
    pub interactive: bool,
    pub buttons_shown: bool,
}

/// The command for `key`, if any.
pub fn command_for_key(key: Key, ctx: KeyContext) -> Option<PlayerCommand> {
    use PlayerCommand as C;
    let arrow = |d: Direction, seek: f64| {
        if ctx.interactive && ctx.buttons_shown {
            C::Vm(Event::Direction(d))
        } else {
            C::SeekBy(seek)
        }
    };
    let interactive = |c: PlayerCommand| ctx.interactive.then_some(c);
    Some(match key {
        Key::Space => C::TogglePause,
        Key::ArrowLeft => arrow(Direction::Left, -5.0),
        Key::ArrowRight => arrow(Direction::Right, 5.0),
        Key::ArrowUp => arrow(Direction::Up, 60.0),
        Key::ArrowDown => arrow(Direction::Down, -60.0),
        Key::Enter => return interactive(C::Activate),
        Key::M => return interactive(C::Vm(Event::MenuCall(MenuKind::Root))),
        Key::T => return interactive(C::Vm(Event::MenuCall(MenuKind::Title))),
        Key::Backspace => return interactive(C::Vm(Event::Resume)),
        Key::PageDown | Key::N => C::NextChapter,
        Key::PageUp | Key::P => C::PrevChapter,
        Key::C => return interactive(C::CycleSeekScope),
        Key::A => C::CycleAudio,
        Key::S => C::CycleSubtitle,
        Key::G => return interactive(C::CycleAngle),
        Key::O => C::Open,
        Key::F => C::ToggleFullscreen,
        Key::H => C::ToggleHud,
        Key::Q => C::Quit,
        _ => {
            return number_key(key)
                .filter(|_| ctx.interactive)
                .map(|n| C::Vm(Event::ButtonSelect(n)));
        }
    })
}

fn number_key(key: Key) -> Option<u8> {
    const DIGITS: [Key; 9] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
    ];
    DIGITS.iter().position(|&k| k == key).map(|i| i as u8 + 1)
}
