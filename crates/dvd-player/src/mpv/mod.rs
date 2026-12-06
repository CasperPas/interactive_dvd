//! The mpv side of the player: locating libmpv, the configured core and
//! its event pump.

pub mod libmpv_locator;
pub mod media_tracks;
pub mod mpv_events;
pub mod mpv_player;

pub use mpv_events::PlayerEvent;
pub use mpv_player::{AudioStart, MpvPlayer};
