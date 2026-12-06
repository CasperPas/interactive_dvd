//! The domains of a disc as inputs to extraction: for each, its VOB set,
//! video attributes, cell address table, VOBU map and the PGCs that play it.

use std::collections::BTreeMap;

use crate::Disc;
use crate::model::{AspectRatio, CellAddress, Pgc, SubpictureAttributes, VideoAttributes};
use crate::source::VobSetKind;

/// Everything extraction needs to know about one domain.
#[derive(Debug, Clone, PartialEq)]
pub struct DomainInput {
    /// Domain id: `vmgm`, `vts<n>m` or `vts<n>t`.
    pub domain: String,
    pub kind: VobSetKind,
    pub video: VideoAttributes,
    pub addresses: Vec<CellAddress>,
    /// VOBU start sectors (VOBU_ADMAP), sorted.
    pub vobu_starts: Vec<u32>,
    /// PGCs whose cells live in this domain (first play counts as `vmgm`).
    pub pgcs: Vec<Pgc>,
    /// Language of each physical subpicture stream, where the attributes
    /// name one (logical streams mapped through the PGCs' stream control).
    pub subpicture_languages: BTreeMap<u8, String>,
}

impl DomainInput {
    /// True for menu domains, whose subpictures feed only the overlay renderer.
    pub fn is_menu(&self) -> bool {
        !matches!(self.kind, VobSetKind::VtsTitle(_))
    }

    /// Physical subpicture stream a player shows with `pgc`'s buttons at
    /// full-frame display: logical stream 0 mapped for the video's aspect
    /// ratio (wide for 16:9, 4:3 otherwise), stream 0 when not mapped.
    pub fn button_subpicture_stream(&self, pgc: &Pgc) -> u8 {
        match pgc.subpicture_control.first() {
            Some(c) if c.available => match self.video.aspect_ratio {
                AspectRatio::SixteenByNine => c.wide,
                _ => c.four_by_three,
            },
            _ => 0,
        }
    }
}

/// Lists the domains of `disc` in disc order: `vmgm`, then for each title
/// set its menus and its titles. Domains without cells are left out.
pub fn disc_domains(disc: &Disc) -> Vec<DomainInput> {
    let mut out = Vec::new();
    let vmg = &disc.vmg;
    let mut vmg_pgcs: Vec<Pgc> = vmg.first_play_pgc.iter().cloned().collect();
    vmg_pgcs.extend(menu_pgcs(vmg.menus.as_ref()));
    out.push(DomainInput {
        domain: "vmgm".to_owned(),
        kind: VobSetKind::VmgMenu,
        video: vmg.menu_streams.video.clone(),
        addresses: vmg.menu_cell_addresses.clone(),
        vobu_starts: vmg.menu_vobu_addresses.clone(),
        subpicture_languages: languages(&vmg_pgcs, vmg.menu_streams.subpicture.as_slice()),
        pgcs: vmg_pgcs,
    });
    for vts in &disc.title_sets {
        let n = vts.number;
        let pgcs = menu_pgcs(vts.menus.as_ref());
        out.push(DomainInput {
            domain: format!("vts{n}m"),
            kind: VobSetKind::VtsMenu(n),
            video: vts.menu_streams.video.clone(),
            addresses: vts.menu_cell_addresses.clone(),
            vobu_starts: vts.menu_vobu_addresses.clone(),
            subpicture_languages: languages(&pgcs, vts.menu_streams.subpicture.as_slice()),
            pgcs,
        });
        let pgcs: Vec<Pgc> = vts.title_pgcs.iter().map(|e| e.pgc.clone()).collect();
        out.push(DomainInput {
            domain: format!("vts{n}t"),
            kind: VobSetKind::VtsTitle(n),
            video: vts.title_streams.video.clone(),
            addresses: vts.title_cell_addresses.clone(),
            vobu_starts: vts.title_vobu_addresses.clone(),
            subpicture_languages: languages(&pgcs, &vts.title_streams.subpicture),
            pgcs,
        });
    }
    out.retain(|d| !d.addresses.is_empty());
    for d in &mut out {
        d.vobu_starts.sort_unstable();
    }
    out
}

fn menu_pgcs(menus: Option<&crate::model::MenuPgcTable>) -> Vec<Pgc> {
    menus
        .into_iter()
        .flat_map(|m| &m.language_units)
        .flat_map(|lu| &lu.pgcs)
        .map(|e| e.pgc.clone())
        .collect()
}

/// Physical stream -> language, through every PGC's subpicture stream
/// control (logical stream `i` uses attributes `attributes[i]`).
fn languages(pgcs: &[Pgc], attributes: &[SubpictureAttributes]) -> BTreeMap<u8, String> {
    let mut out = BTreeMap::new();
    for pgc in pgcs {
        for (control, attr) in pgc.subpicture_control.iter().zip(attributes) {
            let Some(language) = attr.language.as_ref().filter(|_| control.available) else {
                continue;
            };
            for physical in [
                control.four_by_three,
                control.wide,
                control.letterbox,
                control.pan_scan,
            ] {
                out.entry(physical).or_insert_with(|| language.clone());
            }
        }
    }
    out
}
