//! Binds a work directory to the disc it was made from.
//!
//! The first run writes `source.json` into the (empty) work directory: a
//! hash of every IFO file plus the name and size of every VOB file. Each
//! later run compares the disc it is given with that record and refuses to
//! reuse the directory when they differ, so segments and encodes of one
//! disc are never resumed into the pack of another. A non-empty directory
//! without the record (left by an older packer, or holding unrelated files)
//! is refused the same way: nothing in it can be proven to match.

use std::path::Path;

use dvd_parser::source::DvdSource;
use serde::{Deserialize, Serialize};

use crate::error::{Result, TranscodeError, io_err, read_json, write_json};

/// Name of the record inside the work directory.
pub const SOURCE_FINGERPRINT_FILE: &str = "source.json";

/// Identity of a DVD-Video source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFingerprint {
    /// 64-bit FNV-1a over the name, size and bytes of every IFO file, in
    /// name order (hex).
    pub ifo_hash: String,
    /// Name and size in bytes of every VOB file, in name order.
    pub vobs: Vec<(String, u64)>,
}

impl SourceFingerprint {
    /// Fingerprint of `source`.
    pub fn of(source: &dyn DvdSource) -> Result<Self> {
        let mut hash = Fnv1a::new();
        let mut vobs = Vec::new();
        for name in source.list_files() {
            if name.ends_with(".IFO") {
                let bytes = source.read_file(&name)?;
                hash.write(name.as_bytes());
                hash.write(&(bytes.len() as u64).to_le_bytes());
                hash.write(&bytes);
            } else if name.ends_with(".VOB") {
                vobs.push((name.clone(), source.file_size(&name)?));
            }
        }
        Ok(Self {
            ifo_hash: format!("{:016x}", hash.0),
            vobs,
        })
    }

    /// Compact one-line form, for the encode settings fingerprint.
    pub fn key(&self) -> String {
        let vobs: Vec<String> = self.vobs.iter().map(|(n, s)| format!("{n}:{s}")).collect();
        format!("{}/{}", self.ifo_hash, vobs.join(","))
    }
}

/// Makes `work` the work directory of `source`: records the source in a
/// new or empty directory, accepts a directory recorded for the same
/// source, and refuses any other.
pub fn claim_work_dir(work: &Path, source: &dyn DvdSource) -> Result<SourceFingerprint> {
    let current = SourceFingerprint::of(source)?;
    let record = work.join(SOURCE_FINGERPRINT_FILE);
    let in_use = || TranscodeError::WorkDirInUse {
        work: work.to_path_buf(),
    };
    if record.is_file() {
        let stored: SourceFingerprint = read_json(&record).map_err(|_| in_use())?;
        return if stored == current {
            Ok(current)
        } else {
            Err(in_use())
        };
    }
    let has_entries = match std::fs::read_dir(work) {
        Ok(mut entries) => entries.next().is_some(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(io_err(work)(e)),
    };
    if has_entries {
        return Err(in_use());
    }
    std::fs::create_dir_all(work).map_err(io_err(work))?;
    write_json(&record, &current)?;
    Ok(current)
}

/// 64-bit FNV-1a: small, stable across builds and platforms, enough to
/// tell two discs apart (this is an identity check, not a security one).
struct Fnv1a(u64);

impl Fnv1a {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
