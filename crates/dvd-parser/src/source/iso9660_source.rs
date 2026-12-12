//! ISO 9660 image reader: just enough to find `VIDEO_TS` and its file extents.
//!
//! DVD-Video images normally carry a UDF file system plus an ISO 9660 "bridge"
//! describing the same files. Only the ISO 9660 side is read here: volume
//! descriptors from sector 16, the primary volume descriptor's root directory,
//! the `VIDEO_TS` directory, and each file's extents (multi-extent files are
//! joined). An image with UDF descriptors but no usable ISO 9660 side fails
//! with [`ParseError::UdfOnlyImage`].

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::DvdSource;
use super::iso9660_directory::{DirReader, DirectoryRecord, read_exact_at};
use crate::error::{ParseError, Result};

/// Volume descriptors start at this 2048-byte sector.
const FIRST_DESCRIPTOR_SECTOR: u64 = 16;
/// Upper bound on descriptors scanned before giving up on a terminator.
const MAX_DESCRIPTORS: u64 = 64;

/// One file in the image: its byte extents, in order.
#[derive(Debug, Clone)]
struct IsoFile {
    extents: Vec<(u64, u64)>,
    size: u64,
}

/// A DVD source backed by an ISO 9660 image held in any seekable reader.
#[derive(Debug)]
pub struct Iso9660Source<R> {
    label: String,
    image: Mutex<R>,
    files: BTreeMap<String, IsoFile>,
}

impl Iso9660Source<File> {
    /// Opens an image file from disk.
    pub fn open_file(path: &Path) -> Result<Self> {
        let label = path.display().to_string();
        let file = File::open(path).map_err(|e| ParseError::io(&label, e))?;
        Self::from_reader(file, path.to_path_buf())
    }
}

impl<R: Read + Seek + Send> Iso9660Source<R> {
    /// Reads the volume structure of an image; `path` is used in errors only.
    pub fn from_reader(image: R, path: PathBuf) -> Result<Self> {
        Self::from_reader_at_lba(image, path, 0)
    }

    /// Like [`Self::from_reader`], for an image whose volume starts at
    /// disc-absolute sector `volume_base_lba` (a data track behind audio
    /// tracks on a mixed-mode CD, as inside an NRG image): descriptors
    /// start at base + 16 and directory extents are absolute LBAs, which
    /// the caller's reader must present as one disc-absolute stream.
    pub fn from_reader_at_lba(mut image: R, path: PathBuf, volume_base_lba: u64) -> Result<Self> {
        let label = path.display().to_string();
        let image_size = image
            .seek(SeekFrom::End(0))
            .map_err(|e| ParseError::io(&label, e))?;
        let Some(first_descriptor) = FIRST_DESCRIPTOR_SECTOR
            .checked_add(volume_base_lba)
            .filter(|v| *v < u64::MAX / 2048 - MAX_DESCRIPTORS)
        else {
            return Err(ParseError::invalid(
                &label,
                0,
                format!("volume base LBA {volume_base_lba} is too large"),
            ));
        };
        let mut sector = [0u8; 2048];
        let mut primary = None;
        let mut saw_udf = false;
        for index in first_descriptor..first_descriptor + MAX_DESCRIPTORS {
            if (index + 1) * 2048 > image_size {
                break;
            }
            read_exact_at(&mut image, &label, index * 2048, &mut sector)?;
            match &sector[1..6] {
                b"CD001" if sector[0] == 1 && primary.is_none() => primary = Some(sector),
                b"CD001" if sector[0] == 255 => break,
                b"BEA01" | b"NSR02" | b"NSR03" | b"TEA01" => saw_udf = true,
                _ => {}
            }
        }
        let not_dvd = |reason: &str| {
            if saw_udf {
                ParseError::UdfOnlyImage { path: path.clone() }
            } else {
                ParseError::NotDvdSource {
                    path: path.clone(),
                    reason: reason.to_owned(),
                }
            }
        };
        let pvd = primary.ok_or_else(|| not_dvd("no ISO 9660 primary volume descriptor"))?;
        let block_size = u64::from(u16::from_le_bytes([pvd[128], pvd[129]]));
        if !matches!(block_size, 512 | 1024 | 2048) {
            return Err(ParseError::invalid(
                &label,
                first_descriptor * 2048 + 128,
                format!("logical block size {block_size}"),
            ));
        }
        let root = DirectoryRecord::parse(&pvd[156..190], &label, first_descriptor * 2048 + 156)?;
        let mut reader = DirReader {
            image: &mut image,
            label: &label,
            block_size,
            image_size,
        };
        let root_entries = reader.read_dir(&root)?;
        let video_ts = root_entries
            .iter()
            .find(|r| r.is_directory && r.name == "VIDEO_TS")
            .ok_or_else(|| not_dvd("no VIDEO_TS directory in the ISO 9660 tree"))?
            .clone();
        let mut files: BTreeMap<String, IsoFile> = BTreeMap::new();
        // Name of a file whose last record had the multi-extent flag set.
        let mut continuing: Option<String> = None;
        for record in reader.read_dir(&video_ts)? {
            if record.is_directory {
                continue;
            }
            let start = record.extent_lba * block_size;
            if start.saturating_add(record.data_length) > image_size {
                return Err(ParseError::invalid(
                    &label,
                    start,
                    format!("{} extends past the end of the image", record.name),
                ));
            }
            // A multi-extent file is a run of same-named records, each but the
            // last flagged; any other repeated name (an older version) is ignored.
            let joins_previous = continuing.as_deref() == Some(record.name.as_str());
            if joins_previous || !files.contains_key(&record.name) {
                let entry = files.entry(record.name.clone()).or_insert(IsoFile {
                    extents: Vec::new(),
                    size: 0,
                });
                entry.extents.push((start, record.data_length));
                entry.size += record.data_length;
            }
            continuing = record.multi_extent.then(|| record.name.clone());
        }
        Ok(Self {
            label,
            image: Mutex::new(image),
            files,
        })
    }

    fn file(&self, name: &str) -> Result<&IsoFile> {
        self.files
            .get(&name.to_ascii_uppercase())
            .ok_or_else(|| ParseError::FileNotFound {
                file: name.to_owned(),
            })
    }
}

impl<R: Read + Seek + Send + std::fmt::Debug> DvdSource for Iso9660Source<R> {
    fn list_files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    fn file_size(&self, name: &str) -> Result<u64> {
        Ok(self.file(name)?.size)
    }

    fn read_at(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()> {
        let file = self.file(name)?;
        if offset
            .checked_add(buf.len() as u64)
            .is_none_or(|end| end > file.size)
        {
            return Err(ParseError::OutOfBounds {
                file: name.to_owned(),
                offset,
                len: buf.len() as u64,
                size: file.size,
            });
        }
        let mut image = self
            .image
            .lock()
            .map_err(|_| ParseError::invalid(&self.label, 0, "image reader lock poisoned"))?;
        // Walk the extents, copying the part of each that overlaps the request.
        let (mut file_pos, mut done) = (0u64, 0usize);
        for &(start, len) in &file.extents {
            let want = offset + done as u64;
            if done < buf.len() && want < file_pos + len {
                let within = want - file_pos;
                let take = ((len - within) as usize).min(buf.len() - done);
                read_exact_at(
                    &mut *image,
                    name,
                    start + within,
                    &mut buf[done..done + take],
                )?;
                done += take;
            }
            file_pos += len;
        }
        Ok(())
    }
}
