//! Last-used settings, kept as JSON in the per-user config directory
//! (`%APPDATA%\InterDVD` on Windows, `~/.config/InterDVD` on Linux, the
//! XDG-style `~/.config/InterDVD` on macOS). `IDVD_GUI_SETTINGS` names a
//! different settings file (used by scripted runs so they do not touch
//! the user's own settings).

use std::path::{Path, PathBuf};

use dvd_transcode::{AudioSettings, VideoSettings};
use etcetera::BaseStrategy;
use serde::{Deserialize, Serialize};

use crate::settings_mapping::JobRecord;

/// File name of the settings inside the config directory.
const FILE_NAME: &str = "packer-gui.json";

/// Everything remembered between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuiSettings {
    /// ffmpeg binary or folder chosen by the user; `None` uses the included copy, then `PATH`.
    pub ffmpeg: Option<PathBuf>,
    /// Name of the preset the settings came from; `None` once edited.
    pub preset: Option<String>,
    /// Video settings; `None` until a preset fills them.
    pub video: Option<VideoSettings>,
    /// Format-wide audio choices (per-track choices belong to one disc).
    pub audio: AudioSettings,
    /// Folder new output files go to.
    pub output_dir: Option<PathBuf>,
    /// Segments encoded at the same time.
    pub jobs: usize,
    /// Source opened last.
    pub last_source: Option<PathBuf>,
    /// A pack that was started and did not finish; offered for resume.
    pub interrupted: Option<JobRecord>,
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            ffmpeg: None,
            preset: None,
            video: None,
            audio: AudioSettings::default(),
            output_dir: None,
            jobs: 1,
            last_source: None,
            interrupted: None,
        }
    }
}

/// Where the settings live: `IDVD_GUI_SETTINGS`, else the config directory.
pub fn settings_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("IDVD_GUI_SETTINGS") {
        return Some(PathBuf::from(p));
    }
    let base = etcetera::choose_base_strategy().ok()?;
    Some(base.config_dir().join("InterDVD").join(FILE_NAME))
}

/// Reads the settings; a missing or unreadable file gives the defaults.
pub fn load(path: &Path) -> GuiSettings {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Writes the settings through a temporary file and a rename.
pub fn save(path: &Path, settings: &GuiSettings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(settings).map_err(std::io::Error::other)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}
