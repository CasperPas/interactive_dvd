//! Errors in plain language: a sentence saying what went wrong and what
//! to do, followed by the technical detail.

use std::path::Path;

use dvd_transcode::TranscodeError;

/// The source could not be opened or parsed.
pub fn unreadable_source(path: &Path, detail: &str) -> String {
    format!(
        "{} is not a readable DVD-Video disc. Choose a VIDEO_TS folder, the folder that \
         contains it, or an ISO or Nero NRG image of a decrypted disc.\nDetails: {detail}",
        path.display()
    )
}

/// ffmpeg is missing or unusable.
pub fn ffmpeg_problem(detail: &str) -> String {
    format!(
        "ffmpeg is missing or cannot be used. Reinstall InterDVD to restore the included \
         ffmpeg, install ffmpeg 6 or newer and make sure it is on PATH, or choose ffmpeg (or \
         its folder) with \"Choose ffmpeg…\".\nDetails: {detail}"
    )
}

/// Why a pack stopped.
pub fn pack_failure(e: &TranscodeError) -> String {
    let lead = match e {
        TranscodeError::Cancelled => {
            return "Cancelled. Finished segments stay in the work folder; Resume continues \
                    from there."
                .to_owned();
        }
        TranscodeError::Parse(_) => "The disc could not be read.",
        TranscodeError::Tools(_) => {
            "ffmpeg cannot do what these settings need. Pick another encoder on the Video tab \
             or another audio codec."
        }
        TranscodeError::Structure(_) => {
            "The Structure options cannot be applied to this disc. Change them on the \
             Structure tab."
        }
        TranscodeError::Settings(_) => "A setting does not fit this disc.",
        TranscodeError::Validation(_) => {
            "The disc's navigation data failed the final check, so no file was written. Try \
             other Structure options; keep the work folder for a bug report."
        }
        TranscodeError::Verification(_) => {
            "The written file did not pass the read-back check and was left as a .part file."
        }
        TranscodeError::Io { .. } => {
            "A file could not be read or written. Check free space and that the output folder \
             is writable."
        }
        TranscodeError::Process { .. } => "ffmpeg stopped with an error.",
        TranscodeError::TimedOut { .. } => {
            "ffmpeg did not finish in time and was stopped. Check the encoder on the Video tab, or try again."
        }
        TranscodeError::WorkDirInUse { .. } => {
            "The work folder beside the output belongs to another disc. Remove it, or save the \
             .mkv under another name."
        }
        TranscodeError::Extraction(_) | TranscodeError::Timeline(_) => {
            "The disc's video did not line up with its navigation data."
        }
        TranscodeError::Json { .. } | TranscodeError::Probe { .. } => {
            "A file in the work folder is not as expected. Delete the work folder and pack \
             again."
        }
    };
    format!("{lead}\nDetails: {e}")
}
