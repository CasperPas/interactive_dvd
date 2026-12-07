//! Matroska metadata without the payload: global tags and the attachment
//! table, found through the top-level elements before the first cluster
//! and the SeekHead entries (muxers write Tags and Attachments after it).

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::container_error::ContainerError;
use super::ebml_reader::{
    ElementHeader, for_each_child, read_header, read_header_at, read_string, read_uint,
};

const EBML: u32 = 0x1A45_DFA3;
const DOC_TYPE: u32 = 0x4282;
const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const SEEK: u32 = 0x4DBB;
const SEEK_ID: u32 = 0x53AB;
const SEEK_POSITION: u32 = 0x53AC;
const CLUSTER: u32 = 0x1F43_B675;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const TAGS: u32 = 0x1254_C367;
const TAG: u32 = 0x7373;
const TARGETS: u32 = 0x63C0;
const SIMPLE_TAG: u32 = 0x67C8;
const TAG_NAME: u32 = 0x45A3;
const TAG_STRING: u32 = 0x4487;
const ATTACHMENTS: u32 = 0x1941_A469;
const ATTACHED_FILE: u32 = 0x61A7;
const FILE_NAME: u32 = 0x466E;
const FILE_MIME: u32 = 0x4660;
const FILE_DATA: u32 = 0x465C;
/// Targets children that bind a tag to a track, edition, chapter or attachment.
const TARGET_UIDS: [u32; 4] = [0x63C5, 0x63C9, 0x63C4, 0x63C6];

const MAX_TOP_LEVEL: usize = 256;
const MAX_CHILDREN: usize = 65_536;
const MAX_STRING: u64 = 64 * 1024;

/// One attachment: where its data lies in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRef {
    pub name: String,
    pub mime: String,
    pub offset: u64,
    pub size: u64,
}

/// What the probe found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatroskaInfo {
    /// `(name, value)` of every global simple tag, in file order.
    pub global_tags: Vec<(String, String)>,
    pub attachments: Vec<AttachmentRef>,
    /// TrackNumber of each TrackEntry, in file order (libavformat's stream
    /// index is this order).
    pub track_numbers: Vec<u32>,
}

impl MatroskaInfo {
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.global_tags
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn attachment(&self, name: &str) -> Option<&AttachmentRef> {
        self.attachments.iter().find(|a| a.name == name)
    }
}

/// Probes `path`; `Ok(None)` when it is not a Matroska/WebM file. Only a
/// file whose EBML header is complete and names Matroska or WebM counts as
/// one: anything else (another format, or a file cut off inside that
/// header) is `Ok(None)`, so it plays plainly without a notice. Errors are
/// for Matroska files that are damaged further on.
pub fn probe_matroska(path: &Path) -> Result<Option<MatroskaInfo>, ContainerError> {
    let mut r = BufReader::with_capacity(16 * 1024, File::open(path)?);
    let file_len = r.seek(SeekFrom::End(0))?;
    r.seek(SeekFrom::Start(0))?;
    let Ok(ebml) = read_header(&mut r) else {
        return Ok(None);
    };
    let Some(ebml_end) = ebml.end().filter(|&end| ebml.id == EBML && end <= file_len) else {
        return Ok(None);
    };
    let mut doc_type = String::new();
    let scanned = for_each_child(&mut r, ebml.data_start, ebml_end, 64, |r, h| {
        if h.id == DOC_TYPE {
            doc_type = read_string(r, h.size.unwrap_or(0), MAX_STRING)?;
        }
        Ok(())
    });
    if scanned.is_err() || (doc_type != "matroska" && doc_type != "webm") {
        return Ok(None);
    }
    let segment = read_header_at(&mut r, ebml_end)?;
    if segment.id != SEGMENT {
        return Err(ContainerError::malformed(
            "no Segment after the EBML header",
        ));
    }
    let seg_start = segment.data_start;
    let seg_end = segment.end().unwrap_or(file_len).min(file_len);

    let mut info = MatroskaInfo::default();
    let mut targets = BTreeSet::new();
    // Top-level elements up to the first cluster.
    let mut pos = seg_start;
    for _ in 0..MAX_TOP_LEVEL {
        if pos >= seg_end {
            break;
        }
        let h = read_header_at(&mut r, pos)?;
        if h.id == CLUSTER {
            break;
        }
        let Some(end) = h.end().filter(|&e| e <= seg_end) else {
            break;
        };
        visit(&mut r, &h, end, seg_start, &mut info, &mut targets)?;
        pos = end;
    }
    // SeekHead targets past the first cluster (and nested SeekHeads).
    let mut done = BTreeSet::new();
    while let Some(offset) = targets.pop_first() {
        if !done.insert(offset) || done.len() > 16 || offset >= seg_end {
            continue;
        }
        let h = read_header_at(&mut r, offset)?;
        if let Some(end) = h.end().filter(|&e| e <= seg_end) {
            visit(&mut r, &h, end, seg_start, &mut info, &mut targets)?;
        }
    }
    Ok(Some(info))
}

/// Handles one top-level element; SeekHead entries add target offsets.
fn visit<R: Read + Seek>(
    r: &mut R,
    h: &ElementHeader,
    end: u64,
    seg_start: u64,
    info: &mut MatroskaInfo,
    targets: &mut BTreeSet<u64>,
) -> Result<(), ContainerError> {
    match h.id {
        SEEK_HEAD => for_each_child(r, h.data_start, end, MAX_CHILDREN, |r, seek| {
            // Other children (CRC-32, Void) have no Seek fields.
            if seek.id != SEEK {
                return Ok(());
            }
            let (mut id, mut position) = (0u64, None);
            let seek_end = seek.end().unwrap_or(seek.data_start);
            for_each_child(r, seek.data_start, seek_end, 8, |r, f| {
                match f.id {
                    SEEK_ID => id = read_uint(r, f.size.unwrap_or(0))?,
                    SEEK_POSITION => position = Some(read_uint(r, f.size.unwrap_or(0))?),
                    _ => {}
                }
                Ok(())
            })?;
            let wanted = [TAGS, ATTACHMENTS, SEEK_HEAD, TRACKS].map(u64::from);
            if let Some(p) = position.filter(|_| wanted.contains(&id)) {
                targets.insert(seg_start.saturating_add(p));
            }
            Ok(())
        }),
        TAGS if info.global_tags.is_empty() => read_tags(r, h.data_start, end, info),
        ATTACHMENTS if info.attachments.is_empty() => read_attachments(r, h.data_start, end, info),
        TRACKS if info.track_numbers.is_empty() => {
            for_each_child(r, h.data_start, end, MAX_CHILDREN, |r, entry| {
                if entry.id != TRACK_ENTRY {
                    return Ok(());
                }
                let mut number = 0;
                for_each_child(
                    r,
                    entry.data_start,
                    entry.end().unwrap_or(0),
                    MAX_CHILDREN,
                    |r, f| {
                        if f.id == TRACK_NUMBER {
                            number = u32::try_from(read_uint(r, f.size.unwrap_or(0))?).unwrap_or(0);
                        }
                        Ok(())
                    },
                )?;
                info.track_numbers.push(number);
                Ok(())
            })
        }
        _ => Ok(()),
    }
}

fn read_tags<R: Read + Seek>(
    r: &mut R,
    start: u64,
    end: u64,
    info: &mut MatroskaInfo,
) -> Result<(), ContainerError> {
    for_each_child(r, start, end, MAX_CHILDREN, |r, tag| {
        if tag.id != TAG {
            return Ok(());
        }
        let (mut global, mut simple) = (true, Vec::new());
        for_each_child(
            r,
            tag.data_start,
            tag.end().unwrap_or(0),
            MAX_CHILDREN,
            |r, c| {
                match c.id {
                    TARGETS => {
                        for_each_child(r, c.data_start, c.end().unwrap_or(0), 64, |r, t| {
                            if TARGET_UIDS.contains(&t.id)
                                && read_uint(r, t.size.unwrap_or(0))? != 0
                            {
                                global = false;
                            }
                            Ok(())
                        })?
                    }
                    SIMPLE_TAG => {
                        let (mut name, mut value) = (String::new(), String::new());
                        for_each_child(r, c.data_start, c.end().unwrap_or(0), 64, |r, s| {
                            match s.id {
                                TAG_NAME => name = read_string(r, s.size.unwrap_or(0), MAX_STRING)?,
                                TAG_STRING => {
                                    value = read_string(r, s.size.unwrap_or(0), MAX_STRING)?
                                }
                                _ => {}
                            }
                            Ok(())
                        })?;
                        simple.push((name, value));
                    }
                    _ => {}
                }
                Ok(())
            },
        )?;
        if global {
            info.global_tags.extend(simple);
        }
        Ok(())
    })
}

fn read_attachments<R: Read + Seek>(
    r: &mut R,
    start: u64,
    end: u64,
    info: &mut MatroskaInfo,
) -> Result<(), ContainerError> {
    for_each_child(r, start, end, MAX_CHILDREN, |r, file| {
        if file.id != ATTACHED_FILE {
            return Ok(());
        }
        let mut att = AttachmentRef {
            name: String::new(),
            mime: String::new(),
            offset: 0,
            size: 0,
        };
        for_each_child(r, file.data_start, file.end().unwrap_or(0), 64, |r, f| {
            match f.id {
                FILE_NAME => att.name = read_string(r, f.size.unwrap_or(0), MAX_STRING)?,
                FILE_MIME => att.mime = read_string(r, f.size.unwrap_or(0), MAX_STRING)?,
                FILE_DATA => (att.offset, att.size) = (f.data_start, f.size.unwrap_or(0)),
                _ => {}
            }
            Ok(())
        })?;
        info.attachments.push(att);
        Ok(())
    })
}

/// Reads an attachment's data, refusing anything larger than `cap` bytes.
pub fn read_attachment(
    path: &Path,
    att: &AttachmentRef,
    cap: u64,
) -> Result<Vec<u8>, ContainerError> {
    ContainerError::check_size(&att.name, att.size, cap)?;
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(att.offset))?;
    let mut data = vec![0u8; att.size as usize];
    file.read_exact(&mut data)?;
    Ok(data)
}
