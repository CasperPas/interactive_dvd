//! One VobSub track per (title domain, subpicture stream): the segments'
//! `.idx`/`.sub` pairs (written by extraction with the PGC palette, times
//! relative to the segment start) joined into one pair whose timestamps
//! are absolute on the output timeline. ffmpeg muxes the pair, carrying
//! the palette into the track's CodecPrivate.

use std::io::Write;
use std::path::Path;

use crate::error::{Result, TranscodeError, io_err};

/// One segment's pair and how far its times move.
#[derive(Debug, Clone, PartialEq)]
pub struct SubtitlePiece {
    /// `.idx` text.
    pub idx: String,
    /// Byte length of the `.sub` file.
    pub sub_len: u64,
    /// Seconds added to every timestamp.
    pub shift: f64,
}

/// Joins the index files: the header of the first piece, then every
/// piece's entries with shifted timestamps and file positions moved past
/// the earlier `.sub` files. Returns the index and warnings (pieces whose
/// palette differs from the first; the track can carry only one).
pub fn merge_idx(pieces: &[SubtitlePiece]) -> std::result::Result<(String, Vec<String>), String> {
    let mut out = String::new();
    let mut warnings = Vec::new();
    let mut base: u64 = 0;
    let mut palette: Option<&str> = None;
    for (n, piece) in pieces.iter().enumerate() {
        for line in piece.idx.lines() {
            if let Some(rest) = line.strip_prefix("timestamp:") {
                out.push_str(&shift_entry(rest, piece.shift, base)?);
                out.push('\n');
            } else if n == 0 {
                out.push_str(line);
                out.push('\n');
            }
            if let Some(p) = line.strip_prefix("palette:") {
                match palette {
                    None => palette = Some(p.trim()),
                    Some(first) if first != p.trim() => warnings.push(format!(
                        "subtitle piece {} has another palette; the first piece's palette is used",
                        n + 1
                    )),
                    Some(_) => {}
                }
            }
        }
        base += piece.sub_len;
    }
    Ok((out, warnings))
}

/// ` HH:MM:SS:mmm, filepos: XXXXXXXXX` -> shifted entry line.
fn shift_entry(rest: &str, shift: f64, base: u64) -> std::result::Result<String, String> {
    let bad = || format!("bad idx entry {rest:?}");
    let (time, pos) = rest.split_once(", filepos:").ok_or_else(bad)?;
    let parts: Vec<u64> = time
        .trim()
        .split(':')
        .map(|p| p.parse().map_err(|_| bad()))
        .collect::<std::result::Result<_, _>>()?;
    let [h, m, s, ms] = parts[..] else {
        return Err(bad());
    };
    let total = ((h * 3600 + m * 60 + s) * 1000 + ms) as f64 + shift * 1000.0;
    let total = total.round().max(0.0) as u64;
    let pos = u64::from_str_radix(pos.trim(), 16).map_err(|_| bad())? + base;
    Ok(format!(
        "timestamp: {:02}:{:02}:{:02}:{:03}, filepos: {pos:09x}",
        total / 3_600_000,
        total / 60_000 % 60,
        total / 1000 % 60,
        total % 1000
    ))
}

/// Writes the joined pair `<out_stem>.idx`/`.sub` from `(idx, sub, shift)`
/// files (paths relative to `work`); returns the warnings.
pub fn write_track_pair(
    work: &Path,
    files: &[(String, String, f64)],
    out_stem: &str,
) -> Result<Vec<String>> {
    let mut pieces = Vec::with_capacity(files.len());
    let sub_out = work.join(format!("{out_stem}.sub"));
    let mut sub =
        std::io::BufWriter::new(std::fs::File::create(&sub_out).map_err(io_err(&sub_out))?);
    for (idx, sub_file, shift) in files {
        let idx_path = work.join(idx);
        let text = std::fs::read_to_string(&idx_path).map_err(io_err(&idx_path))?;
        let sub_path = work.join(sub_file);
        let bytes = std::fs::read(&sub_path).map_err(io_err(&sub_path))?;
        sub.write_all(&bytes).map_err(io_err(&sub_out))?;
        pieces.push(SubtitlePiece {
            idx: text,
            sub_len: bytes.len() as u64,
            shift: *shift,
        });
    }
    sub.flush().map_err(io_err(&sub_out))?;
    let (idx, warnings) = merge_idx(&pieces).map_err(TranscodeError::Timeline)?;
    let idx_out = work.join(format!("{out_stem}.idx"));
    std::fs::write(&idx_out, idx).map_err(io_err(&idx_out))?;
    Ok(warnings)
}
