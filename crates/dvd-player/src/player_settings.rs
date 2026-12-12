//! What the player remembers between runs (volume, mute, seek scope), as JSON in the
//! per-user config directory next to the packer's settings
//! (`%APPDATA%\InterDVD\player.json` on Windows, `~/.config/InterDVD/`
//! elsewhere). `IDVD_PLAYER_SETTINGS` names a different file (scripted runs
//! use it so they leave the user's settings alone).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use etcetera::BaseStrategy;
use serde::{Deserialize, Serialize};

use crate::dvd::seek_guard::SeekScope;

const FILE_NAME: &str = "player.json";
/// Changes are written at most this often (scrolling changes the volume
/// many times a second); the last change is written on exit.
const SAVE_INTERVAL: Duration = Duration::from_secs(1);

/// Remembered state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerSettings {
    /// Percent, 0..=100.
    pub volume: f64,
    pub muted: bool,
    /// Range user seeks cover (the PGC/title, or one chapter).
    pub seek_scope: SeekScope,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            volume: 100.0,
            muted: false,
            seek_scope: SeekScope::Pgc,
        }
    }
}

/// Where the settings live: `IDVD_PLAYER_SETTINGS`, else the config dir.
pub fn settings_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("IDVD_PLAYER_SETTINGS") {
        return Some(PathBuf::from(p));
    }
    let base = etcetera::choose_base_strategy().ok()?;
    Some(base.config_dir().join("InterDVD").join(FILE_NAME))
}

/// Reads the settings; a missing or unreadable file gives the defaults.
pub fn load(path: &Path) -> PlayerSettings {
    let mut s: PlayerSettings = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    s.volume = if s.volume.is_finite() {
        s.volume.clamp(0.0, 100.0)
    } else {
        100.0
    };
    s
}

/// Writes the settings through a temporary file and a rename.
pub fn save(path: &Path, settings: &PlayerSettings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(settings).map_err(std::io::Error::other)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The settings file plus the state of pending writes.
#[derive(Debug)]
pub struct SettingsStore {
    path: Option<PathBuf>,
    /// What will be remembered.
    pub current: PlayerSettings,
    /// What mpv reports now (differs in mute while `--mute` applies).
    pub live: PlayerSettings,
    saved: PlayerSettings,
    last_write: Option<Instant>,
}

impl SettingsStore {
    /// Loads from the default location.
    pub fn open() -> Self {
        let path = settings_path();
        let current = path.as_deref().map(load).unwrap_or_default();
        Self {
            path,
            current,
            live: current,
            saved: current,
            last_write: None,
        }
    }

    /// Records the volume and mute mpv reports; the mute is remembered
    /// only when `remember_mute` (not while `--mute` applies).
    pub fn update(&mut self, volume: Option<f64>, muted: Option<bool>, remember_mute: bool) {
        if let Some(v) = volume.filter(|v| v.is_finite()) {
            self.current.volume = v.clamp(0.0, 100.0);
            self.live.volume = self.current.volume;
        }
        if let Some(m) = muted {
            self.live.muted = m;
            if remember_mute {
                self.current.muted = m;
            }
        }
    }

    /// Remembers the seek scope (the HUD toggle); written like the volume.
    pub fn set_seek_scope(&mut self, scope: SeekScope) {
        self.current.seek_scope = scope;
        self.live.seek_scope = scope;
    }

    /// A change waits to be written.
    pub fn dirty(&self) -> bool {
        self.current != self.saved && self.path.is_some()
    }

    /// Writes a pending change unless one was written very recently
    /// (`force`: write now, for exit).
    pub fn flush(&mut self, now: Instant, force: bool) {
        let due = self
            .last_write
            .is_none_or(|t| now.duration_since(t) >= SAVE_INTERVAL);
        if self.current == self.saved || !(force || due) {
            return;
        }
        let Some(path) = &self.path else { return };
        match save(path, &self.current) {
            Ok(()) => {
                self.saved = self.current;
                self.last_write = Some(now);
                crate::plog!(
                    "settings",
                    "saved volume {:.0} muted {} to {}",
                    self.current.volume,
                    self.current.muted,
                    path.display()
                );
            }
            Err(e) => crate::plog!("settings", "cannot save {}: {e}", path.display()),
        }
    }
}
