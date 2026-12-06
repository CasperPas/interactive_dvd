//! `.idx`/`.sub` pair of one title subpicture stream of a segment, written
//! as `.part` files and renamed when the segment ends.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use dvd_parser::error::{ParseError, Result};
use dvd_parser::vob::{DomainInput, Segment};
use dvd_spu::palette::rgb_palette;
use dvd_spu::{IdxHeader, VobSubWriter};

use super::segment_records::VobSubRecord;

/// An open VobSub pair.
#[derive(Debug)]
pub struct VobSubOut {
    writer: VobSubWriter<BufWriter<File>, BufWriter<File>>,
    stream: u8,
    language: Option<String>,
    /// Final paths; the files are written at `<path>.part` first.
    idx: PathBuf,
    sub: PathBuf,
}

fn part(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

fn create(path: &Path) -> Result<BufWriter<File>> {
    File::create(part(path))
        .map(BufWriter::new)
        .map_err(|e| ParseError::io(&path.display().to_string(), e))
}

/// Opens `<segment>.sp<stream>.idx/.sub` with the palette of the segment's
/// first cell that has one; timestamps count from `origin_pts`.
pub fn open_vobsub(
    dir: &Path,
    input: &DomainInput,
    segment: &Segment,
    stream: u8,
    origin_pts: u64,
) -> Result<VobSubOut> {
    let palette = segment
        .cells
        .iter()
        .find_map(|c| c.presentation.as_ref())
        .map(|p| rgb_palette(&p.palette))
        .unwrap_or_default();
    let language = input.subpicture_languages.get(&stream).cloned();
    let header = IdxHeader {
        width: u32::from(input.video.width),
        height: u32::from(input.video.height),
        palette,
        language: language.clone(),
    };
    let idx = dir.join(format!("{}.sp{stream}.idx", segment.name));
    let sub = dir.join(format!("{}.sp{stream}.sub", segment.name));
    let writer = VobSubWriter::new(create(&idx)?, create(&sub)?, &header, stream, origin_pts)
        .map_err(|e| ParseError::io(&idx.display().to_string(), e))?;
    Ok(VobSubOut {
        writer,
        stream,
        language,
        idx,
        sub,
    })
}

impl VobSubOut {
    /// Passes one pack on (packs of other streams are ignored).
    pub fn write_pack(&mut self, pack: &[u8]) -> Result<()> {
        self.writer
            .write_pack(pack)
            .map(|_| ())
            .map_err(|e| ParseError::io(&self.sub.display().to_string(), e))
    }

    /// Flushes, renames both files into place and describes them.
    pub fn finish(self) -> Result<VobSubRecord> {
        let entries = self.writer.entries;
        let label = self.idx.display().to_string();
        self.writer
            .finish()
            .map_err(|e| ParseError::io(&label, e))?;
        for path in [&self.idx, &self.sub] {
            std::fs::rename(part(path), path)
                .map_err(|e| ParseError::io(&path.display().to_string(), e))?;
        }
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
        Ok(VobSubRecord {
            stream: self.stream,
            idx: name(&self.idx).unwrap_or_default(),
            sub: name(&self.sub).unwrap_or_default(),
            entries,
            language: self.language,
        })
    }
}
