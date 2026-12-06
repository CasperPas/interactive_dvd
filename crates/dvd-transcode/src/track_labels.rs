//! Names and attributes of muxed tracks: physical stream numbers, the
//! IFO audio attributes of a stream, and human-readable track titles.

use std::path::Path;

use dvd_parser::Disc;
use dvd_parser::model::{AudioAttributes, AudioCoding};
use dvd_parser::vob::{DomainPlan, ElementaryStream};

pub fn stream_number(s: ElementaryStream) -> u8 {
    match s {
        ElementaryStream::Ac3(n)
        | ElementaryStream::Dts(n)
        | ElementaryStream::Lpcm(n)
        | ElementaryStream::MpegAudio(n) => n,
        _ => 0,
    }
}

/// Audio attributes of physical stream `n` of a domain: the attribute
/// entry of the logical stream a PGC of the domain maps to `n` (the
/// entry with the same number when no PGC maps it).
pub fn audio_attributes<'a>(
    disc: &'a Disc,
    plans: &[DomainPlan],
    domain: &str,
    n: u8,
) -> Option<&'a AudioAttributes> {
    let logical = plans
        .iter()
        .filter(|p| p.input.domain == domain)
        .flat_map(|p| &p.input.pgcs)
        .find_map(|pgc| {
            pgc.audio_control
                .iter()
                .position(|c| c.available && c.stream_number == n)
        })
        .unwrap_or(usize::from(n));
    let list = if domain == "vmgm" {
        &disc.vmg.menu_streams.audio
    } else {
        let rest = domain.strip_prefix("vts")?;
        let (num, kind) = rest.split_at(rest.len().checked_sub(1)?);
        let vts = disc
            .title_sets
            .iter()
            .find(|v| v.number.to_string() == num)?;
        if kind == "m" {
            &vts.menu_streams.audio
        } else {
            &vts.title_streams.audio
        }
    };
    list.get(logical)
}

pub fn coding_label(s: ElementaryStream, attrs: Option<&AudioAttributes>) -> String {
    let codec = match attrs.map(|a| a.coding) {
        Some(AudioCoding::Ac3) => "AC3",
        Some(AudioCoding::Dts) => "DTS",
        Some(AudioCoding::Lpcm) => "LPCM",
        Some(AudioCoding::Mpeg1 | AudioCoding::Mpeg2Extended) => "MPEG",
        _ => match s {
            ElementaryStream::Dts(_) => "DTS",
            ElementaryStream::Lpcm(_) => "LPCM",
            ElementaryStream::MpegAudio(_) => "MPEG",
            _ => "AC3",
        },
    };
    match attrs {
        Some(a) => format!(
            "{codec} {}ch{}",
            a.channels,
            a.language
                .as_ref()
                .map_or(String::new(), |l| format!(", {l}"))
        ),
        None => codec.to_owned(),
    }
}

/// `vts2t` -> `VTS 2 titles`, `vts1m` -> `VTS 1 menus`, `vmgm` -> `VMG menus`.
pub fn domain_label(domain: &str) -> String {
    if domain == "vmgm" {
        return "VMG menus".to_owned();
    }
    let rest = domain.trim_start_matches("vts");
    let (num, kind) = rest.split_at(rest.len().saturating_sub(1));
    format!("VTS {num} {}", if kind == "m" { "menus" } else { "titles" })
}

/// `DVD_SOURCE_TITLE`: the disc's provider id, else the source's folder
/// or file name.
pub fn source_title(disc: &dvd_parser::Disc, source: &Path) -> String {
    let provider = disc.vmg.header.provider_id.trim();
    if !provider.is_empty() {
        return provider.to_owned();
    }
    let path = if source
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("VIDEO_TS"))
    {
        source.parent().unwrap_or(source)
    } else {
        source
    };
    path.file_stem()
        .map_or_else(|| "DVD".to_owned(), |s| s.to_string_lossy().into_owned())
}
