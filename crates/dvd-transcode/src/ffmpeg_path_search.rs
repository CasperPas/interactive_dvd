//! Searching `PATH` (and, on macOS, Homebrew's folders) for an ffmpeg and
//! ffprobe pair. Used when neither the user nor the bundle names a copy.

use std::path::PathBuf;

use crate::error::{Result, TranscodeError};

/// Folders searched after `PATH`. A Finder-started app gets only the system
/// folders in `PATH`, so Homebrew's folders are tried on macOS as well.
const MACOS_EXTRA_DIRS: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

/// The folders to search: every `PATH` entry, then the macOS fallbacks.
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .collect();
    if cfg!(target_os = "macos") {
        dirs.extend(MACOS_EXTRA_DIRS.iter().map(PathBuf::from));
    }
    dirs
}

/// The first folder in `dirs` holding both `ffmpeg_exe` and `ffprobe_exe`.
/// The two must come from the same folder, so a folder with only one of
/// them is skipped.
pub fn find_tool_folder(ffmpeg_exe: &str, ffprobe_exe: &str, dirs: &[PathBuf]) -> Result<PathBuf> {
    dirs.iter()
        .find(|dir| dir.join(ffmpeg_exe).is_file() && dir.join(ffprobe_exe).is_file())
        .cloned()
        .ok_or_else(|| TranscodeError::Tools(not_found_message(ffmpeg_exe, ffprobe_exe)))
}

/// Text for the case where no folder holds both tools.
fn not_found_message(ffmpeg_exe: &str, ffprobe_exe: &str) -> String {
    if cfg!(target_os = "macos") {
        format!(
            "{ffmpeg_exe} and {ffprobe_exe} not found together on PATH or in Homebrew's folders; \
             install ffmpeg with `brew install ffmpeg` or give its location with --ffmpeg"
        )
    } else {
        format!(
            "{ffmpeg_exe} and {ffprobe_exe} not found together on PATH; \
             install ffmpeg or give its location with --ffmpeg"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("idvd-locator-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_the_first_folder_holding_both_tools() {
        let empty = temp_dir("empty");
        let both = temp_dir("both");
        std::fs::write(both.join("ffmpeg"), b"").unwrap();
        std::fs::write(both.join("ffprobe"), b"").unwrap();
        let found = find_tool_folder("ffmpeg", "ffprobe", &[empty.clone(), both.clone()]);
        assert_eq!(found.unwrap(), both);
    }

    #[test]
    fn skips_a_folder_holding_only_one_tool() {
        let only_ffmpeg = temp_dir("only-ffmpeg");
        let only_ffprobe = temp_dir("only-ffprobe");
        let both = temp_dir("both-split");
        std::fs::write(only_ffmpeg.join("ffmpeg"), b"").unwrap();
        std::fs::write(only_ffprobe.join("ffprobe"), b"").unwrap();
        std::fs::write(both.join("ffmpeg"), b"").unwrap();
        std::fs::write(both.join("ffprobe"), b"").unwrap();
        let dirs = [only_ffmpeg, only_ffprobe, both.clone()];
        assert_eq!(find_tool_folder("ffmpeg", "ffprobe", &dirs).unwrap(), both);
    }

    #[test]
    fn reports_not_found_when_no_folder_holds_both() {
        let one = temp_dir("lonely");
        std::fs::write(one.join("ffmpeg"), b"").unwrap();
        let err = find_tool_folder("ffmpeg", "ffprobe", &[one]).unwrap_err();
        assert!(err.to_string().contains("ffprobe not found together"));
    }

    #[test]
    fn search_dirs_put_path_before_homebrew_folders() {
        let dirs = search_dirs();
        if cfg!(target_os = "macos") {
            assert_eq!(dirs.last().unwrap(), &PathBuf::from("/opt/local/bin"));
            assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
        }
    }
}
