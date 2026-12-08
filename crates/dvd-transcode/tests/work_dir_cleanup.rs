//! A finished pack's work folder is removed, but only what the packer wrote.

use std::path::{Path, PathBuf};

use dvd_transcode::source_fingerprint::SOURCE_FINGERPRINT_FILE;
use dvd_transcode::work_dir_cleanup::remove_work_dir;

/// A scratch directory under the system temp dir, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("idvd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A folder with everything a pack leaves.
fn packed_work_dir(root: &Path) -> PathBuf {
    let work = root.join("film.work");
    for dir in ["segments", "overlays", "enc", "mux", "verify"] {
        std::fs::create_dir_all(work.join(dir)).expect("folder");
        std::fs::write(work.join(dir).join("piece"), b"x").expect("piece");
    }
    for file in [
        "button-sets.json",
        "overlays.zip",
        "sector-map.json",
        SOURCE_FINGERPRINT_FILE,
    ] {
        std::fs::write(work.join(file), b"x").expect("file");
    }
    work
}

#[test]
fn a_finished_packs_folder_is_removed_and_its_neighbours_stay() {
    let s = Scratch::new("cleanup-all");
    let work = packed_work_dir(&s.0);
    std::fs::write(work.join(".DS_Store"), b"x").expect("finder file");
    std::fs::write(s.0.join("film.mkv"), b"x").expect("output");
    assert!(remove_work_dir(&work).expect("removes"));
    assert!(!work.exists());
    assert!(s.0.join("film.mkv").is_file());
}

#[test]
fn a_foreign_file_stays_and_the_folder_keeps_its_source_record() {
    let s = Scratch::new("cleanup-foreign");
    let work = packed_work_dir(&s.0);
    std::fs::write(work.join("notes.txt"), b"mine").expect("foreign file");
    assert!(!remove_work_dir(&work).expect("runs"));
    assert!(!work.join("enc").exists());
    assert!(work.join("notes.txt").is_file());
    assert!(work.join(SOURCE_FINGERPRINT_FILE).is_file());
}

#[test]
fn a_folder_without_a_source_record_is_not_touched() {
    let s = Scratch::new("cleanup-unowned");
    let work = packed_work_dir(&s.0);
    std::fs::remove_file(work.join(SOURCE_FINGERPRINT_FILE)).expect("no record");
    assert!(!remove_work_dir(&work).expect("runs"));
    assert!(work.join("enc").join("piece").is_file());
}
