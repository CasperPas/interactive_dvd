//! Opening a DAO NRG image as a DVD source: pick its data track and
//! hand the virtual image to the ISO 9660 backend.
//!
//! Track selection: tracks a CUES/CUEX entry marks as data (control
//! bit 0x40) are tried in disc order; the first that opens as an ISO
//! 9660 image wins. With no cue chunk at all, every track is tried and
//! the ISO backend arbitrates (audio sectors fail its payload probe).
//! If the only candidate fails, its error is returned verbatim, so a
//! CD-ROM NRG reports the same "no VIDEO_TS" as a non-DVD ISO.

use std::fs::File;
use std::path::Path;

use super::iso9660_source::Iso9660Source;
use super::nrg_chunks::{NrgImage, NrgTrack};
use super::nrg_reader::NrgReader;
use super::DvdSource;
use crate::error::{ParseError, Result};

/// Opens the data track of an already-recognised NRG image.
pub fn open_matched(path: &Path, image: NrgImage) -> Result<Box<dyn DvdSource>> {
    let marked: Vec<&NrgTrack> = image.tracks.iter().filter(|t| t.data_candidate).collect();
    let candidates: Vec<&NrgTrack> = if marked.is_empty() && !image.saw_cuex && !image.tracks.is_empty() {
        image.tracks.iter().collect()
    } else {
        marked
    };
    let mut first_error: Option<ParseError> = None;
    for track in candidates {
        match try_track(path, track) {
            Ok(source) => return Ok(Box::new(source)),
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    Err(first_error.unwrap_or_else(|| no_data_track_error(path, &image)))
}

fn try_track(path: &Path, track: &NrgTrack) -> Result<Iso9660Source<NrgReader<File>>> {
    let label = path.display().to_string();
    let file = File::open(path).map_err(|e| ParseError::io(&label, e))?;
    let reader = NrgReader::new(file, label, track)?;
    Iso9660Source::from_reader_at_lba(reader, path.to_path_buf(), track.disc_lba)
}

fn no_data_track_error(path: &Path, image: &NrgImage) -> ParseError {
    let reason = if image.tracks.is_empty() && image.has_tao {
        "track-at-once (TAO) NRG images are not supported; burn a disc-at-once (DAO) image"
            .to_owned()
    } else if image.tracks.is_empty() {
        "NRG image has no tracks".to_owned()
    } else {
        format!(
            "NRG image has no data track ({} audio tracks)",
            image.tracks.len()
        )
    };
    ParseError::NotDvdSource {
        path: path.to_path_buf(),
        reason,
    }
}
