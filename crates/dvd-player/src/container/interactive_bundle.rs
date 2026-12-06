//! Interactive file detection: the `DVD_INTERACTIVE_FORMAT` tag, then the
//! manifest and the overlay images it names, all held in memory.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dvd_core::manifest::{Manifest, TimelineUnit};

use super::container_error::ContainerError;
use super::matroska_probe::{MatroskaInfo, probe_matroska, read_attachment};
use super::overlay_images::{OverlayImage, decode_png};
use super::stored_zip_reader::StoredZip;

/// Highest manifest major version this player understands.
pub const SUPPORTED_FORMAT_MAJOR: u32 = 1;
/// Global tag marking an interactive file.
pub const FORMAT_TAG: &str = "DVD_INTERACTIVE_FORMAT";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
const MAX_OVERLAY_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;
/// Total decoded overlay pixels (about 1 GiB of RGBA).
const MAX_OVERLAY_PIXELS: u64 = 256 * 1024 * 1024;

/// Manifest and decoded overlay images of an interactive file.
#[derive(Debug, Clone)]
pub struct InteractiveBundle {
    pub format_version: String,
    pub manifest: Arc<Manifest>,
    /// Overlay images by their name in `overlays.zip`.
    pub images: HashMap<String, OverlayImage>,
    /// TrackNumbers in TrackEntry order (see [`super::MatroskaInfo`]).
    pub track_numbers: Vec<u32>,
}

/// How to play a file.
#[derive(Debug)]
pub enum Detection {
    /// Not interactive: plain playback.
    Plain,
    Interactive(Box<InteractiveBundle>),
    /// Interactive but unusable here: plain playback, with this notice.
    Fallback {
        notice: String,
    },
}

/// Detects how to play `path` and how long that took.
pub fn detect(path: &Path) -> (Detection, Duration) {
    let started = Instant::now();
    let detection = match probe_matroska(path) {
        Ok(Some(info)) => match info.tag(FORMAT_TAG) {
            Some(version) => interactive(path, &info, version),
            None => Detection::Plain,
        },
        Ok(None) => Detection::Plain,
        Err(e) => Detection::Fallback {
            notice: format!("Cannot read the container metadata ({e}); playing without menus."),
        },
    };
    (detection, started.elapsed())
}

/// Major number of a `major.minor` version string.
fn major_of(version: &str) -> Option<u32> {
    version.trim().split('.').next()?.parse().ok()
}

fn interactive(path: &Path, info: &MatroskaInfo, version: &str) -> Detection {
    match major_of(version) {
        Some(major) if major <= SUPPORTED_FORMAT_MAJOR => {}
        _ => {
            return Detection::Fallback {
                notice: format!(
                    "Menu format {version} is newer than this player supports \
                     ({SUPPORTED_FORMAT_MAJOR}.x); playing without menus."
                ),
            };
        }
    }
    match load(path, info, version) {
        Ok(bundle) => Detection::Interactive(Box::new(bundle)),
        Err(e) => Detection::Fallback {
            notice: format!("Menus unavailable: {e}; playing without menus."),
        },
    }
}

fn load(
    path: &Path,
    info: &MatroskaInfo,
    version: &str,
) -> Result<InteractiveBundle, ContainerError> {
    let att = info
        .attachment("manifest.json")
        .ok_or(ContainerError::MissingAttachment("manifest.json"))?;
    let manifest: Manifest =
        serde_json::from_slice(&read_attachment(path, att, MAX_MANIFEST_BYTES)?)?;
    if major_of(&manifest.format_version).is_none_or(|m| m > SUPPORTED_FORMAT_MAJOR) {
        return Err(ContainerError::malformed(format!(
            "manifest format {} is not supported",
            manifest.format_version
        )));
    }
    if manifest.timeline_unit != TimelineUnit::Seconds || manifest.video.is_none() {
        return Err(ContainerError::malformed(
            "manifest has no measured timeline or video track",
        ));
    }
    let images = load_overlays(path, info, &manifest)?;
    Ok(InteractiveBundle {
        format_version: version.to_owned(),
        manifest: Arc::new(manifest),
        images,
        track_numbers: info.track_numbers.clone(),
    })
}

/// Decodes the images the button sets name; nothing else in the archive
/// is read.
fn load_overlays(
    path: &Path,
    info: &MatroskaInfo,
    manifest: &Manifest,
) -> Result<HashMap<String, OverlayImage>, ContainerError> {
    let mut names: Vec<&str> = manifest
        .button_sets
        .iter()
        .flat_map(|s| {
            let buttons = s
                .buttons
                .iter()
                .flat_map(|b| [b.select.as_deref(), b.action.as_deref()]);
            std::iter::once(s.base.as_deref()).chain(buttons)
        })
        .flatten()
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut images = HashMap::new();
    if names.is_empty() {
        return Ok(images);
    }
    let att = info
        .attachment("overlays.zip")
        .ok_or(ContainerError::MissingAttachment("overlays.zip"))?;
    let zip = StoredZip::open(read_attachment(path, att, MAX_OVERLAY_ARCHIVE_BYTES)?)?;
    let mut pixels = 0u64;
    for name in names {
        let image = decode_png(name, zip.read(name)?)?;
        pixels += u64::from(image.width) * u64::from(image.height);
        ContainerError::check_size("decoded overlays (pixels)", pixels, MAX_OVERLAY_PIXELS)?;
        images.insert(name.to_owned(), image);
    }
    Ok(images)
}

#[cfg(test)]
mod tests {
    use super::major_of;

    #[test]
    fn major_version_parsing() {
        assert_eq!(major_of("1.1"), Some(1));
        assert_eq!(major_of("2"), Some(2));
        assert_eq!(major_of("x.1"), None);
    }
}
