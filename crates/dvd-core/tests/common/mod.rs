//! Builders for small synthetic manifests used by the interpreter tests.
#![allow(dead_code)]

use dvd_core::manifest::*;
use dvd_core::vm::{Action, Event, Interpreter, VmCommand};

pub fn cmd(hex: &str) -> VmCommand {
    VmCommand::from_hex(hex).expect("valid command hex")
}

pub fn cmds(hexes: &[&str]) -> Vec<VmCommand> {
    hexes.iter().map(|h| cmd(h)).collect()
}

/// A sequential PGC with `cells` cells (`<domain>/v<number>c<i>`), one
/// program per cell.
pub fn pgc(domain: &str, number: u16, cells: u8) -> Pgc {
    Pgc {
        number,
        domain: domain.to_owned(),
        entry: None,
        parental_mask: 0,
        playback_mode: PlaybackMode::Sequential,
        next: None,
        prev: None,
        goup: None,
        still_time: 0,
        uops: 0,
        audio_map: [(0, 0), (1, 1)].into(),
        subpicture_map: [(
            0,
            SubpictureMapping {
                four_by_three: 0,
                wide: 1,
                letterbox: 2,
                panscan: 3,
            },
        )]
        .into(),
        palette: Vec::new(),
        programs: (1..=cells).collect(),
        pre: Vec::new(),
        post: Vec::new(),
        cell_cmds: Vec::new(),
        cells: (1..=cells)
            .map(|c| Cell {
                cell_ref: format!("{domain}/v{number}c{c}"),
                still_time: 0,
                cmd: 0,
                block_mode: BlockMode::Normal,
                block_type: BlockType::None,
            })
            .collect(),
    }
}

/// Empty manifest with domains vmgm, vts1m, vts1t (English menus) and a
/// first-play PGC running `fp_pre`.
pub fn manifest(fp_pre: &[&str]) -> Manifest {
    let mut m = Manifest::empty();
    let menu = |wide| DomainInfo {
        wide,
        menu_languages: vec!["en".to_owned()],
        overlay: None,
    };
    m.domains.insert("vmgm".into(), menu(false));
    m.domains.insert("vts1m".into(), menu(false));
    m.domains.insert(
        "vts1t".into(),
        DomainInfo {
            wide: true,
            menu_languages: Vec::new(),
            overlay: None,
        },
    );
    let mut fp = pgc("fp", 0, 0);
    fp.pre = cmds(fp_pre);
    m.pgcs.insert(FIRST_PLAY_KEY.into(), fp);
    m.first_play_pgc = Some(FIRST_PLAY_KEY.into());
    m
}

pub fn add_title_pgc(m: &mut Manifest, p: Pgc) {
    m.pgcs.insert(title_pgc_key(1, p.number), p);
}

pub fn add_menu_pgc(m: &mut Manifest, domain: &str, p: Pgc) {
    m.pgcs.insert(menu_pgc_key(domain, 1, p.number), p);
}

/// Adds disc title `ttn` = VTS 1 title `vts_ttn` with chapters (pgcn, pg).
pub fn add_title(m: &mut Manifest, ttn: u8, vts_ttn: u8, angles: u8, chapters: &[(u16, u16)]) {
    let ptt = chapters
        .iter()
        .map(|&(pgcn, pg)| PartOfTitle {
            pgc: title_pgc_key(1, pgcn),
            pg,
        })
        .collect();
    m.titles.push(Title {
        ttn,
        vts: 1,
        vts_ttn,
        angles,
        ptt,
        skipped: false,
    });
}

/// A button: (auto_action, [up, down, left, right], command hex).
pub fn button(id: u8, auto_action: bool, nav: [u8; 4], command: &str) -> Button {
    Button {
        id,
        rect: [0, 0, 10, 10],
        auto_action,
        nav: ButtonNav {
            up: nav[0],
            down: nav[1],
            left: nav[2],
            right: nav[3],
        },
        select: None,
        action: None,
        cmd: cmd(command),
    }
}

pub fn add_buttons(m: &mut Manifest, cell_ref: &str, forced: (u8, u8), buttons: Vec<Button>) {
    m.button_sets.push(ButtonSet {
        cell_ref: cell_ref.to_owned(),
        from: 0.0,
        to: 100.0,
        base: None,
        forced_select: forced.0,
        forced_action: forced.1,
        buttons,
    });
}

/// A VM on `m` (seed 7) after `Start`, with the start actions.
pub fn started(m: Manifest) -> (Interpreter, Vec<Action>) {
    let mut vm = Interpreter::new(m, 7);
    let actions = vm.step(Event::Start);
    (vm, actions)
}

/// Timeline refs of the `PlayCell` actions.
pub fn played(actions: &[Action]) -> Vec<String> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::PlayCell { cell_ref, .. } => Some(cell_ref.clone()),
            _ => None,
        })
        .collect()
}

/// Feeds `CellEnd` (and `StillEnd` for any still) `n` times; returns the
/// refs of the cells played meanwhile.
pub fn play_on(vm: &mut Interpreter, n: usize) -> Vec<String> {
    let mut cells = Vec::new();
    for _ in 0..n {
        let mut actions = vm.step(Event::CellEnd);
        if actions.iter().any(|a| matches!(a, Action::Still(_))) {
            actions.extend(vm.step(Event::StillEnd));
        }
        cells.extend(played(&actions));
    }
    cells
}

/// SPRM `n` of the VM.
pub fn sprm(vm: &Interpreter, n: usize) -> u16 {
    vm.state().registers.sprm(n)
}

pub fn gprm(vm: &Interpreter, n: usize) -> u16 {
    vm.state().registers.gprm(n)
}
