//! The audio and subtitle tracks a pack of a disc would hold, read from
//! the IFO files alone (before extraction), with the tags the per-track
//! options use.
//!
//! Physical stream numbers come from the PGCs' stream control tables, as
//! the extracted segments carry them: audio of every domain, subpictures
//! of title domains only (menu subpictures become overlay images). A
//! stream the VOBs never carry gives no track in the pack; an option on
//! it is reported as a warning.

use std::collections::BTreeMap;

use dvd_parser::Disc;
use dvd_parser::model::{AudioAttributes, AudioCoding, Pgc, SubpictureAttributes};
use dvd_parser::vob::ElementaryStream;

use crate::matroska_mux::{TrackKind, track_tag};
use crate::track_labels::{coding_label, domain_label};

/// One track as the options see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogTrack {
    /// `vts1t/audio/0`.
    pub tag: String,
    pub domain: String,
    pub kind: TrackKind,
    /// Physical stream number.
    pub stream: u8,
    /// `VTS 1 titles audio 0 (AC3 2ch, en)`.
    pub label: String,
    /// LPCM audio (cannot be copied).
    pub lpcm: bool,
}

/// Every track of `disc`, domains in disc order (VMG menus, then per
/// title set its menus and titles), audio before subtitles.
pub fn track_catalog(disc: &Disc) -> Vec<CatalogTrack> {
    let vmg_pgcs = menu_pgcs(disc.vmg.menus.as_ref());
    let mut out = audio_tracks("vmgm", &vmg_pgcs, &disc.vmg.menu_streams.audio);
    for vts in &disc.title_sets {
        let menu_domain = format!("vts{}m", vts.number);
        let menus = menu_pgcs(vts.menus.as_ref());
        out.extend(audio_tracks(&menu_domain, &menus, &vts.menu_streams.audio));
        let title_domain = format!("vts{}t", vts.number);
        let titles: Vec<&Pgc> = vts.title_pgcs.iter().map(|e| &e.pgc).collect();
        out.extend(audio_tracks(
            &title_domain,
            &titles,
            &vts.title_streams.audio,
        ));
        out.extend(subtitle_tracks(
            &title_domain,
            &titles,
            &vts.title_streams.subpicture,
        ));
    }
    out
}

fn menu_pgcs(table: Option<&dvd_parser::model::MenuPgcTable>) -> Vec<&Pgc> {
    table
        .iter()
        .flat_map(|t| &t.language_units)
        .flat_map(|u| u.pgcs.iter().map(|e| &e.pgc))
        .collect()
}

/// Physical audio streams of a domain with the attributes of the logical
/// stream mapped to each (logical = physical when no PGC maps any).
fn audio_tracks(domain: &str, pgcs: &[&Pgc], attrs: &[AudioAttributes]) -> Vec<CatalogTrack> {
    let mut physical: BTreeMap<u8, usize> = BTreeMap::new();
    for pgc in pgcs {
        for (logical, c) in pgc.audio_control.iter().enumerate() {
            if c.available && logical < attrs.len() {
                physical.entry(c.stream_number).or_insert(logical);
            }
        }
    }
    if physical.is_empty() {
        physical = (0..attrs.len()).map(|i| (i as u8, i)).collect();
    }
    physical
        .into_iter()
        .map(|(n, logical)| {
            let a = &attrs[logical];
            let stream = match a.coding {
                AudioCoding::Lpcm => ElementaryStream::Lpcm(n),
                AudioCoding::Dts => ElementaryStream::Dts(n),
                AudioCoding::Mpeg1 | AudioCoding::Mpeg2Extended => ElementaryStream::MpegAudio(n),
                _ => ElementaryStream::Ac3(n),
            };
            CatalogTrack {
                tag: track_tag(domain, TrackKind::Audio, n),
                domain: domain.to_owned(),
                kind: TrackKind::Audio,
                stream: n,
                label: format!(
                    "{} audio {n} ({})",
                    domain_label(domain),
                    coding_label(stream, Some(a))
                ),
                lpcm: a.coding == AudioCoding::Lpcm,
            }
        })
        .collect()
}

/// Physical subpicture streams of a title domain (every display variant).
fn subtitle_tracks(
    domain: &str,
    pgcs: &[&Pgc],
    attrs: &[SubpictureAttributes],
) -> Vec<CatalogTrack> {
    let mut physical: BTreeMap<u8, usize> = BTreeMap::new();
    for pgc in pgcs {
        for (logical, c) in pgc.subpicture_control.iter().enumerate() {
            if c.available && logical < attrs.len() {
                for n in [c.four_by_three, c.wide, c.letterbox, c.pan_scan] {
                    physical.entry(n).or_insert(logical);
                }
            }
        }
    }
    physical
        .into_iter()
        .map(|(n, logical)| {
            let language = attrs[logical]
                .language
                .as_ref()
                .map_or(String::new(), |l| format!(" ({l})"));
            CatalogTrack {
                tag: track_tag(domain, TrackKind::Subtitle, n),
                domain: domain.to_owned(),
                kind: TrackKind::Subtitle,
                stream: n,
                label: format!("{} subpicture {n}{language}", domain_label(domain)),
                lpcm: false,
            }
        })
        .collect()
}
