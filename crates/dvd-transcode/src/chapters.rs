//! The ffmetadata input of the final mux: global tags and one Matroska
//! chapter per part of title (PTT), for players without the DVD VM.
//!
//! A chapter starts at the first cell of its program and ends at the end
//! of the program's last cell. Chapters are sorted by start time. Titles
//! that share cells (alternative versions of one feature) yield parts with
//! equal starts; one Matroska chapter list cannot hold those (ffmpeg's
//! muxer keeps only the first of equal starts), so they become one chapter
//! named after every part it stands for. The manifest keeps every title's
//! PTT table for the interactive player.

use dvd_core::manifest::{FORMAT_VERSION, Manifest};

/// One chapter in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub start_ms: i64,
    pub end_ms: i64,
    pub title: String,
}

/// Chapters of every kept title of a final manifest (seconds timeline),
/// parts with equal starts merged.
pub fn title_chapters(m: &Manifest) -> Vec<Chapter> {
    let ms = |s: f64| (s * 1000.0).round() as i64;
    let mut out = Vec::new();
    for title in m.titles.iter().filter(|t| !t.skipped) {
        for (n, part) in (1..).zip(&title.ptt) {
            let Some(pgc) = m.pgcs.get(&part.pgc) else {
                continue;
            };
            let program = usize::from(part.pg);
            let first = program
                .checked_sub(1)
                .and_then(|i| pgc.programs.get(i))
                .map(|&c| usize::from(c));
            let last = pgc
                .programs
                .get(program)
                .map_or(pgc.cells.len(), |&c| usize::from(c) - 1);
            let range = |cell: usize| {
                pgc.cells
                    .get(cell.checked_sub(1)?)
                    .and_then(|c| m.timeline.get(&c.cell_ref))
            };
            let (Some(start), Some(end)) = (first.and_then(range), range(last)) else {
                continue;
            };
            let start_ms = ms(start.start);
            out.push(Chapter {
                start_ms,
                end_ms: ms(end.end).max(start_ms + 1),
                title: format!("Title {}, Chapter {n}", title.ttn),
            });
        }
    }
    out.sort_by_key(|c| (c.start_ms, c.end_ms));
    merge_equal_starts(out)
}

/// One chapter per start time: names joined with ` / `, the longest end.
fn merge_equal_starts(sorted: Vec<Chapter>) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::with_capacity(sorted.len());
    for c in sorted {
        match out.last_mut() {
            Some(last) if last.start_ms == c.start_ms => {
                last.end_ms = last.end_ms.max(c.end_ms);
                last.title.push_str(" / ");
                last.title.push_str(&c.title);
            }
            _ => out.push(c),
        }
    }
    out
}

/// ffmetadata text: global tags (no explicit target type, so Matroska's
/// default 50 applies) and the chapters.
pub fn ffmetadata(source_title: &str, chapters: &[Chapter]) -> String {
    let mut text = String::from(";FFMETADATA1\n");
    text.push_str(&format!(
        "DVD_INTERACTIVE_FORMAT={}\n",
        escape(FORMAT_VERSION)
    ));
    text.push_str(&format!("DVD_SOURCE_TITLE={}\n", escape(source_title)));
    for c in chapters {
        text.push_str(&format!(
            "\n[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={}\n",
            c.start_ms,
            c.end_ms,
            escape(&c.title)
        ));
    }
    text
}

/// Makes `value` safe as one ffmetadata value: every control character
/// (newline, carriage return, NUL, tab, ...) becomes a space, because
/// ffmpeg's reader ends a line on unescaped `\r`, `\n` or NUL and the values
/// are one-line labels, some read raw from the disc; then the ffmetadata
/// special characters (`=`, `;`, `#`, `\`) are escaped.
pub fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_control() {
            out.push(' ');
            continue;
        }
        if matches!(ch, '=' | ';' | '#' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}
