//! Small manifest pieces for the player tests.
#![allow(dead_code)]

use dvd_core::manifest::*;
use dvd_core::vm::VmCommand;

/// A button with rectangle `[x0, y0, x1, y1]` (inclusive) and images.
pub fn button(id: u8, rect: [u16; 4]) -> Button {
    Button {
        id,
        rect,
        auto_action: false,
        nav: ButtonNav {
            up: id,
            down: id,
            left: id,
            right: id,
        },
        select: Some(format!("b{id}s.png")),
        action: Some(format!("b{id}a.png")),
        cmd: VmCommand::from_hex("0000000000000000").expect("nop"),
    }
}

pub fn button_set(cell_ref: &str, base: Option<&str>, buttons: Vec<Button>) -> ButtonSet {
    ButtonSet {
        cell_ref: cell_ref.to_owned(),
        from: 0.0,
        to: 1.0,
        base: base.map(str::to_owned),
        forced_select: 0,
        forced_action: 0,
        buttons,
    }
}

/// A PGC of `domain` whose cells are the given (cell_ref, block mode, block type).
pub fn pgc_with_cells(domain: &str, cells: &[(&str, BlockMode, BlockType)]) -> Pgc {
    Pgc {
        number: 1,
        domain: domain.to_owned(),
        entry: None,
        parental_mask: 0,
        playback_mode: PlaybackMode::Sequential,
        next: None,
        prev: None,
        goup: None,
        still_time: 0,
        uops: 0,
        audio_map: Default::default(),
        subpicture_map: Default::default(),
        palette: Vec::new(),
        programs: (1..=cells.len() as u8).collect(),
        pre: Vec::new(),
        post: Vec::new(),
        cell_cmds: Vec::new(),
        cells: cells
            .iter()
            .map(|&(r, block_mode, block_type)| Cell {
                cell_ref: r.to_owned(),
                still_time: 0,
                cmd: 0,
                block_mode,
                block_type,
            })
            .collect(),
    }
}

/// A manifest whose timeline holds `ranges` (cell_ref, start, end).
pub fn manifest_with_timeline(ranges: &[(&str, f64, f64)]) -> Manifest {
    let mut m = Manifest::empty();
    for &(r, start, end) in ranges {
        m.timeline
            .insert(r.to_owned(), TimelineRange { start, end });
    }
    m
}
