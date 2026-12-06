//! First-play targets the Structure tab offers: the disc's own first play,
//! every title, every menu that has an entry PGC, and every VMG menu PGC.

use dvd_core::manifest::FirstPlayTarget;
use dvd_core::vm::MenuKind;
use dvd_parser::Disc;
use dvd_parser::model::{MenuPgcTable, MenuType, PgcKind};

use crate::structure_tree::menu_name;

/// One choice: its label and the target (`None` keeps the disc's own).
pub type FirstPlayChoice = (String, Option<FirstPlayTarget>);

pub fn first_play_choices(disc: &Disc) -> Vec<FirstPlayChoice> {
    let mut out: Vec<FirstPlayChoice> = vec![("Disc default".to_owned(), None)];
    for ttn in 1..=disc.vmg.titles.len() {
        let ttn = ttn as u8;
        out.push((format!("Title {ttn}"), Some(FirstPlayTarget::Title { ttn })));
    }
    for (kind, menu) in entry_menus(disc.vmg.menus.as_ref()) {
        let label = format!("VMG {} menu", menu_name(kind));
        out.push((label, Some(FirstPlayTarget::VmgMenu { menu })));
    }
    for vts in &disc.title_sets {
        for (kind, menu) in entry_menus(vts.menus.as_ref()) {
            let label = format!("VTS {} {} menu", vts.number, menu_name(kind));
            let target = FirstPlayTarget::VtsMenu {
                vts: vts.number,
                menu,
            };
            out.push((label, Some(target)));
        }
    }
    let vmg_pgcs = disc
        .vmg
        .menus
        .as_ref()
        .and_then(|t| t.language_units.first())
        .map_or(0, |u| u.pgcs.len());
    for pgcn in 1..=vmg_pgcs as u16 {
        out.push((
            format!("VMG menu PGC {pgcn}"),
            Some(FirstPlayTarget::VmgPgc { pgcn }),
        ));
    }
    out
}

/// Menu types (and their jump ids) with an entry PGC in the first language
/// unit; a jump by menu id lands in the current language. Menus without
/// a jump id cannot be targeted.
fn entry_menus(table: Option<&MenuPgcTable>) -> Vec<(MenuType, u8)> {
    let mut menus: Vec<(MenuType, u8)> = table
        .and_then(|t| t.language_units.first())
        .into_iter()
        .flat_map(|u| &u.pgcs)
        .filter_map(|e| match e.kind {
            PgcKind::Menu { entry: true, menu } => menu_id(menu).map(|id| (menu, id)),
            _ => None,
        })
        .collect();
    menus.dedup();
    menus
}

fn menu_id(menu: MenuType) -> Option<u8> {
    let kind = match menu {
        MenuType::Title => MenuKind::Title,
        MenuType::Root => MenuKind::Root,
        MenuType::Subpicture => MenuKind::Subpicture,
        MenuType::Audio => MenuKind::Audio,
        MenuType::Angle => MenuKind::Angle,
        MenuType::Chapter => MenuKind::Chapter,
        MenuType::Other(_) => return None,
    };
    Some(kind.menu_id())
}
