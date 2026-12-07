//! A work directory belongs to the disc it was made from: the same disc
//! resumes it, any other disc (or a folder an older packer left without a
//! record) is refused with an error that names the folder.

use std::path::{Path, PathBuf};

use dvd_transcode::TranscodeError;
use dvd_transcode::source_fingerprint::{SOURCE_FINGERPRINT_FILE, claim_work_dir};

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

/// Writes a `VIDEO_TS` folder with the given IFO bytes and VOB size.
fn disc(root: &Path, name: &str, ifo: &[u8], vob_len: usize) -> PathBuf {
    let dir = root.join(name).join("VIDEO_TS");
    std::fs::create_dir_all(&dir).expect("disc dir");
    std::fs::write(dir.join("VIDEO_TS.IFO"), ifo).expect("ifo");
    std::fs::write(dir.join("VTS_01_0.IFO"), b"vts").expect("vts ifo");
    std::fs::write(dir.join("VTS_01_1.VOB"), vec![0u8; vob_len]).expect("vob");
    dir
}

fn claim(work: &Path, disc: &Path) -> dvd_transcode::Result<()> {
    let source = dvd_parser::open(disc).expect("source opens");
    claim_work_dir(work, source.as_ref()).map(|_| ())
}

fn refused(result: dvd_transcode::Result<()>, work: &Path) {
    match result {
        Err(e @ TranscodeError::WorkDirInUse { .. }) => {
            let text = e.to_string();
            assert!(text.contains(&work.display().to_string()), "{text}");
            assert!(text.contains("remove that folder"), "{text}");
        }
        other => panic!("expected the work folder to be refused, got {other:?}"),
    }
}

#[test]
fn same_disc_resumes_and_another_disc_is_refused() {
    let s = Scratch::new("work-binding");
    let a = disc(&s.0, "a", b"disc a", 4096);
    let work = s.0.join("out.work");
    claim(&work, &a).expect("a new work folder is claimed");
    assert!(work.join(SOURCE_FINGERPRINT_FILE).is_file());
    std::fs::create_dir_all(work.join("segments")).expect("segments");
    claim(&work, &a).expect("the same disc resumes");

    let other_ifo = disc(&s.0, "b", b"disc b", 4096);
    refused(claim(&work, &other_ifo), &work);
    let other_vob = disc(&s.0, "c", b"disc a", 8192);
    refused(claim(&work, &other_vob), &work);
    // Refusing leaves the folder as it was.
    assert!(work.join("segments").is_dir());
    claim(&work, &a).expect("still the work folder of disc a");
}

#[test]
fn folder_without_a_record_is_refused_unless_empty() {
    let s = Scratch::new("work-legacy");
    let a = disc(&s.0, "a", b"disc a", 2048);
    let legacy = s.0.join("legacy.work");
    std::fs::create_dir_all(legacy.join("segments")).expect("legacy layout");
    refused(claim(&legacy, &a), &legacy);
    assert!(!legacy.join(SOURCE_FINGERPRINT_FILE).exists());

    let empty = s.0.join("empty.work");
    std::fs::create_dir_all(&empty).expect("empty dir");
    claim(&empty, &a).expect("an empty folder is claimed");

    let corrupt = s.0.join("corrupt.work");
    std::fs::create_dir_all(&corrupt).expect("dir");
    std::fs::write(corrupt.join(SOURCE_FINGERPRINT_FILE), b"{").expect("record");
    refused(claim(&corrupt, &a), &corrupt);
}

#[test]
fn default_work_dir_sits_beside_the_output() {
    assert_eq!(
        dvd_transcode::default_work_dir(Path::new("out/film.mkv")),
        Path::new("out/film.work")
    );
}
