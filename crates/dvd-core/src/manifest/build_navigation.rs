//! `Disc -> Manifest`: the navigation part of the manifest, from IFO data only.

use dvd_parser::Disc;
use dvd_parser::model::{AspectRatio, CellAddress, MenuPgcTable, VideoAttributes};

use super::build_navigation_pgc::{PgcPlace, convert_entry, convert_pgc};
use super::timeline::{TimelineRange, timeline_key};
use super::title::{PartOfTitle, Title};
use super::tracks::DomainInfo;
use super::vts_title_domain;
use super::{FIRST_PLAY_KEY, Manifest, menu_pgc_key, title_pgc_key, vts_menu_domain};

/// Builds the navigation manifest of `disc`.
///
/// The timeline holds sector ranges (`timeline_unit: sectors`) taken from
/// each domain's cell address table; `tracks` and `button_sets` are empty.
pub fn build_navigation(disc: &Disc) -> Manifest {
    let mut m = Manifest::empty();
    let vmg = &disc.vmg;
    add_domain(&mut m, "vmgm", &vmg.menu_streams.video, vmg.menus.as_ref());
    add_timeline(&mut m, "vmgm", &vmg.menu_cell_addresses);
    if let Some(fp) = &vmg.first_play_pgc {
        // First play stands outside any PGC table: number 0, no PGC links.
        let key_of = |_: u16| FIRST_PLAY_KEY.to_owned();
        let place = PgcPlace {
            domain: "fp",
            cell_domain: "vmgm",
            key_of: &key_of,
        };
        let mut pgc = convert_pgc(fp, 0, &place);
        (pgc.next, pgc.prev, pgc.goup) = (None, None, None);
        m.pgcs.insert(FIRST_PLAY_KEY.to_owned(), pgc);
        m.first_play_pgc = Some(FIRST_PLAY_KEY.to_owned());
    }
    add_menus(&mut m, "vmgm", vmg.menus.as_ref());

    for vts in &disc.title_sets {
        let (menu_domain, title_domain) =
            (vts_menu_domain(vts.number), vts_title_domain(vts.number));
        add_domain(
            &mut m,
            &menu_domain,
            &vts.menu_streams.video,
            vts.menus.as_ref(),
        );
        add_domain(&mut m, &title_domain, &vts.title_streams.video, None);
        add_timeline(&mut m, &menu_domain, &vts.menu_cell_addresses);
        add_timeline(&mut m, &title_domain, &vts.title_cell_addresses);
        add_menus(&mut m, &menu_domain, vts.menus.as_ref());
        let key_of = |n: u16| title_pgc_key(vts.number, n);
        let place = PgcPlace {
            domain: &title_domain,
            cell_domain: &title_domain,
            key_of: &key_of,
        };
        for (n, entry) in (1u16..).zip(&vts.title_pgcs) {
            m.pgcs.insert(key_of(n), convert_entry(entry, n, &place));
        }
    }

    m.titles = (1u8..)
        .zip(&vmg.titles)
        .map(|(ttn, t)| build_title(disc, ttn, t))
        .collect();
    if let Some(country) = vmg
        .parental_management
        .as_ref()
        .and_then(|p| p.countries.first())
    {
        m.parental_masks = country.levels.clone();
    }
    m
}

fn add_domain(
    m: &mut Manifest,
    domain: &str,
    video: &VideoAttributes,
    menus: Option<&MenuPgcTable>,
) {
    let info = DomainInfo {
        wide: video.aspect_ratio == AspectRatio::SixteenByNine,
        menu_languages: menus
            .map(|t| {
                t.language_units
                    .iter()
                    .map(|u| u.language.clone())
                    .collect()
            })
            .unwrap_or_default(),
        overlay: None,
    };
    m.domains.insert(domain.to_owned(), info);
}

/// One timeline unit per (VOB ID, Cell ID). An interleaved cell has several
/// C_ADT pieces; its range spans from the first to the last of them.
fn add_timeline(m: &mut Manifest, domain: &str, addresses: &[CellAddress]) {
    for a in addresses {
        let (start, end) = (f64::from(a.first_sector), f64::from(a.last_sector) + 1.0);
        m.timeline
            .entry(timeline_key(domain, a.vob_id, a.cell_id))
            .and_modify(|r| {
                r.start = r.start.min(start);
                r.end = r.end.max(end);
            })
            .or_insert(TimelineRange { start, end });
    }
}

fn add_menus(m: &mut Manifest, domain: &str, menus: Option<&MenuPgcTable>) {
    let Some(menus) = menus else { return };
    for (lu, unit) in (1u8..).zip(&menus.language_units) {
        let key_of = |n: u16| menu_pgc_key(domain, lu, n);
        let place = PgcPlace {
            domain,
            cell_domain: domain,
            key_of: &key_of,
        };
        for (n, entry) in (1u16..).zip(&unit.pgcs) {
            m.pgcs.insert(key_of(n), convert_entry(entry, n, &place));
        }
    }
}

fn build_title(disc: &Disc, ttn: u8, t: &dvd_parser::model::TitleInfo) -> Title {
    let parts = disc
        .title_sets
        .iter()
        .find(|v| v.number == t.title_set)
        .and_then(|v| {
            v.parts_of_title
                .get(usize::from(t.vts_title_number).wrapping_sub(1))
        });
    Title {
        ttn,
        vts: t.title_set,
        vts_ttn: t.vts_title_number,
        angles: t.angle_count,
        ptt: parts
            .map(|p| {
                p.iter()
                    .map(|p| PartOfTitle {
                        pgc: title_pgc_key(t.title_set, p.pgc_number),
                        pg: p.program_number,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        skipped: false,
    }
}
