//! Base, select and action images: the same subpicture pixels recoloured
//! inside each button rectangle, colour group 0 keeping the base look, and
//! pairing a collected set with the subpicture active at its start.

mod common;

use common::spu_unit;
use dvd_parser::model::{Command, PaletteEntry};
use dvd_parser::vob::{CellPresentation, CollectedButtonSet, Highlight, PciButton, SpuPacket};
use dvd_spu::render_button_set::render_button_set;
use dvd_spu::{ButtonSetOverlay, DecodedSpu};

fn button(x0: u16, y0: u16, x1: u16, y1: u16, color_group: u8) -> PciButton {
    PciButton {
        color_group,
        x_start: x0,
        x_end: x1,
        y_start: y0,
        y_end: y1,
        auto_action: false,
        up: 0,
        down: 0,
        left: 0,
        right: 0,
        command: Command([0; 8]),
    }
}

/// 8 x 4 subpicture at (10, 20): left half code 1, right half code 2.
fn spu() -> Vec<u8> {
    let row: Vec<u8> = (0..8).map(|x| if x < 4 { 1 } else { 2 }).collect();
    spu_unit(&vec![row; 4], 10, 20, 0x0210, 0x0F80)
}

/// Palette: entry n has R = 10 * n, G = B = 0 (built from YCrCb).
fn palette() -> [[u8; 3]; 16] {
    let mut p = [[0u8; 3]; 16];
    for (i, e) in p.iter_mut().enumerate() {
        *e = [10 * i as u8, 0, 0];
    }
    p
}

#[test]
fn highlight_recolours_only_spu_pixels_inside_the_rect() {
    let decoded = DecodedSpu::decode(&spu(), 64, 48).unwrap();
    // Group 1: select colours 5/6/7/8 at contrast 15, action 9/10/11/12 at 15.
    let table = [[0x8765_FFFF, 0xCBA9_FFFF], [0; 2], [0; 2]];
    let buttons = [
        button(12, 18, 15, 25, 1),
        button(14, 21, 30, 22, 0),
        button(40, 40, 30, 30, 1),
    ];
    let out = render_button_set(Some(&decoded), &palette(), &buttons, &table, (64, 48));
    assert_eq!((out.base.width, out.base.height), (64, 48));
    assert_eq!(
        out.base.get(10, 20),
        [10, 0, 0, 136],
        "code 1: colour 1, contrast 8"
    );
    assert_eq!(
        out.base.get(14, 20),
        [20, 0, 0, 255],
        "code 2: colour 2, contrast 15"
    );
    assert_eq!(out.base.get(9, 20)[3], 0);

    let b1 = out.buttons[0].as_ref().unwrap();
    assert_eq!((b1.select.width, b1.select.height), (4, 8));
    assert_eq!(
        b1.select.get(0, 2),
        [60, 0, 0, 255],
        "(12,20) code 1 -> select colour 6"
    );
    assert_eq!(
        b1.action.get(0, 2),
        [100, 0, 0, 255],
        "(12,20) code 1 -> action colour 10"
    );
    assert_eq!(
        b1.select.get(0, 0),
        [0, 0, 0, 0],
        "outside the subpicture stays clear"
    );

    let b2 = out.buttons[1].as_ref().unwrap();
    assert_eq!(
        b2.select.get(0, 0),
        out.base.get(14, 21),
        "colour group 0 keeps the base"
    );
    assert_eq!(b2.select, b2.action);
    assert!(out.buttons[2].is_none(), "reversed rectangle");
}

#[test]
fn transparent_base_and_no_subpicture() {
    let table = [[0xFFFF_FFFF, 0xFFFF_FFFF], [0; 2], [0; 2]];
    let out = render_button_set(None, &palette(), &[button(0, 0, 3, 3, 1)], &table, (16, 16));
    assert!(out.base.pixels.iter().all(|&b| b == 0));
    assert!(
        out.buttons[0]
            .as_ref()
            .unwrap()
            .select
            .pixels
            .iter()
            .all(|&b| b == 0)
    );
    assert!(out.base.to_png().unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn overlay_uses_the_unit_active_at_the_set_start() {
    let hl_button = button(10, 20, 17, 23, 1);
    let highlight = Highlight {
        status: 1,
        start_ptm: 2000,
        end_ptm: 9000,
        button_select_end_ptm: 0,
        group_count: 1,
        group_display_types: [4, 0, 0],
        button_offset: 0,
        button_count: 1,
        numeric_select_count: 0,
        forced_select: 0,
        forced_action: 0,
        buttons: vec![hl_button],
        groups: vec![vec![hl_button]],
        color_table: [[0x3333_FFFF, 0x4444_FFFF], [0; 2], [0; 2]],
    };
    let set = CollectedButtonSet {
        vob_id: 1,
        cell_id: 1,
        from: 0.0,
        to: 1.0,
        start_ptm: 2000,
        end_ptm: 9000,
        highlight,
    };
    let presentation = CellPresentation {
        palette: (0..16)
            .map(|i| PaletteEntry {
                y: 16 + i * 10,
                cr: 128,
                cb: 128,
            })
            .collect(),
        subpicture_stream: 1,
    };
    let mut overlay = ButtonSetOverlay::new();
    let unit = |stream, pts| SpuPacket {
        stream,
        pts,
        data: spu(),
    };
    overlay.subpicture(1, 1, unit(1, 1000));
    overlay.subpicture(1, 1, unit(1, 1500));
    overlay.subpicture(1, 1, unit(0, 1800)); // other stream
    overlay.subpicture(1, 1, unit(1, 2500)); // after the start
    let r = overlay.render(&set, Some(&presentation), (64, 48)).unwrap();
    assert_eq!((r.stream, r.spu_pts), (1, Some(1500)));
    assert!(r.images.base.get(10, 20)[3] > 0);

    overlay.end_cell(1, 1);
    let none = overlay.render(&set, Some(&presentation), (64, 48)).unwrap();
    assert_eq!(none.spu_pts, None);
    overlay.subpicture(
        1,
        1,
        SpuPacket {
            stream: 1,
            pts: 3000,
            data: vec![0, 4, 0, 9],
        },
    );
    assert!(
        overlay.render(&set, Some(&presentation), (64, 48)).is_err(),
        "bad unit"
    );
    let fallback = ButtonSetOverlay::render_without_spu(&set, Some(&presentation), (64, 48));
    assert!(fallback.images.base.pixels.iter().all(|&b| b == 0));
}
