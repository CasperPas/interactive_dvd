//! Where the ffmpeg shipped with InterDVD sits, relative to the running
//! program. The folders differ per operating system (see the packaging
//! layout in `docs/deployment-guide.md`).

use std::path::{Path, PathBuf};

/// Folders that may hold the bundled tools, in search order, for the
/// program running from `program_dir` on the operating system `os`
/// (`std::env::consts::OS` names: `windows`, `macos`, `linux`).
pub fn bundled_folder_candidates(program_dir: &Path, os: &str) -> Vec<PathBuf> {
    match os {
        "windows" => vec![program_dir.join("ffmpeg")],
        // The app bundle's helper folder first, then the command-line layout.
        "macos" => vec![
            program_dir.join("../Helpers/ffmpeg/bin"),
            program_dir.join("ffmpeg/bin"),
        ],
        "linux" => vec![program_dir.join("../lib/interdvd/ffmpeg/bin")],
        _ => Vec::new(),
    }
}

/// The first candidate folder that holds `ffmpeg_exe`, if any. Only ffmpeg
/// is checked here; the caller checks ffprobe next to it.
pub fn find_bundled_folder(program_dir: &Path, os: &str, ffmpeg_exe: &str) -> Option<PathBuf> {
    bundled_folder_candidates(program_dir, os)
        .into_iter()
        .find(|dir| dir.join(ffmpeg_exe).is_file())
}

/// The folder of the running program, the base of the bundled lookup.
pub fn current_program_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_bundles_beside_the_program() {
        let dir = Path::new("C:/InterDVD");
        assert_eq!(
            bundled_folder_candidates(dir, "windows"),
            vec![dir.join("ffmpeg")]
        );
    }

    #[test]
    fn macos_app_bundle_is_tried_before_the_command_line_layout() {
        let dir = Path::new("/Applications/InterDVD.app/Contents/MacOS");
        assert_eq!(
            bundled_folder_candidates(dir, "macos"),
            vec![dir.join("../Helpers/ffmpeg/bin"), dir.join("ffmpeg/bin")]
        );
    }

    #[test]
    fn linux_uses_the_library_folder_of_the_prefix() {
        let dir = Path::new("/usr/bin");
        assert_eq!(
            bundled_folder_candidates(dir, "linux"),
            vec![dir.join("../lib/interdvd/ffmpeg/bin")]
        );
    }

    #[test]
    fn unknown_systems_have_no_bundled_folder() {
        assert!(bundled_folder_candidates(Path::new("/x"), "freebsd").is_empty());
    }

    #[test]
    fn finds_the_first_candidate_holding_ffmpeg() {
        let root = std::env::temp_dir().join(format!("idvd-bundled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let program_dir = root.join("bin");
        let bundled = program_dir.join("ffmpeg");
        std::fs::create_dir_all(&bundled).unwrap();
        std::fs::write(bundled.join("ffmpeg.exe"), b"").unwrap();
        let found = find_bundled_folder(&program_dir, "windows", "ffmpeg.exe");
        assert_eq!(found, Some(bundled));
        assert_eq!(
            find_bundled_folder(&program_dir, "windows", "missing.exe"),
            None
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
