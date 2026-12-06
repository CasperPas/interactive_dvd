//! NAV pack splitting and PCI highlight decoding on hand-built packs.

use dvd_parser::vob::{parse_pci, split_nav_pack};

/// A 2048-byte NAV pack whose PCI payload is `pci` (padded to 979 bytes).
fn nav_pack(pci: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; 2048];
    p[..4].copy_from_slice(&[0, 0, 1, 0xBA]);
    p[4] = 0x44;
    p[13] = 0xF8;
    p[14..20].copy_from_slice(&[0, 0, 1, 0xBB, 0x00, 0x12]);
    p[0x26..0x2C].copy_from_slice(&[0, 0, 1, 0xBF, 0x03, 0xD4]);
    p[0x2C] = 0x00;
    p[0x2D..0x2D + pci.len()].copy_from_slice(pci);
    p[0x400..0x406].copy_from_slice(&[0, 0, 1, 0xBF, 0x03, 0xFA]);
    p[0x406] = 0x01;
    p
}

fn pci_with_two_buttons() -> Vec<u8> {
    let mut d = vec![0u8; 979];
    d[0..4].copy_from_slice(&1234u32.to_be_bytes());
    d[0x0C..0x10].copy_from_slice(&90_000u32.to_be_bytes());
    d[0x10..0x14].copy_from_slice(&135_000u32.to_be_bytes());
    d[0x60..0x62].copy_from_slice(&1u16.to_be_bytes()); // status: new
    d[0x6E..0x70].copy_from_slice(&0x1000u16.to_be_bytes()); // one group
    d[0x71] = 2; // buttons
    d[0x74] = 2; // forced select
    // Button 1: colour group 1, x 100..300, y 200..250, auto action, nav up 2.
    let b1 = 0x8E;
    d[b1] = 0x40 | (100 >> 4) as u8;
    d[b1 + 1] = ((100 & 0x0F) << 4) as u8 | (300 >> 8) as u8;
    d[b1 + 2] = (300 & 0xFF) as u8;
    d[b1 + 3] = 0x40 | (200 >> 4) as u8;
    d[b1 + 4] = ((200 & 0x0F) << 4) as u8;
    d[b1 + 5] = 250;
    d[b1 + 6] = 2;
    d[b1 + 10..b1 + 18].copy_from_slice(&[0x30, 0x02, 0, 0, 0, 0x01, 0, 0]);
    d
}

#[test]
fn nav_pack_yields_pci_and_highlight_buttons() {
    let pack = nav_pack(&pci_with_two_buttons());
    let nav = split_nav_pack(&pack).expect("NAV pack recognised");
    assert_eq!(nav.pci.len(), 979);
    assert_eq!(nav.dsi.len(), 1017);
    let pci = parse_pci(nav.pci).expect("PCI decodes");
    assert_eq!(
        (pci.nav_pack_sector, pci.vobu_start_ptm, pci.vobu_end_ptm),
        (1234, 90_000, 135_000)
    );
    let hl = pci.highlight.expect("highlight present");
    assert_eq!((hl.status, hl.group_count, hl.button_count), (1, 1, 2));
    assert_eq!((hl.forced_select, hl.forced_action), (2, 0));
    assert_eq!(hl.buttons.len(), 2);
    let b = hl.buttons[0];
    assert_eq!(
        (b.color_group, b.x_start, b.x_end, b.y_start, b.y_end),
        (1, 100, 300, 200, 250)
    );
    assert!(b.auto_action);
    assert_eq!((b.up, b.down, b.left, b.right), (2, 0, 0, 0));
    assert_eq!(b.command.0, [0x30, 0x02, 0, 0, 0, 0x01, 0, 0]);
}

#[test]
fn no_highlight_and_non_nav_packs() {
    let mut pci = pci_with_two_buttons();
    pci[0x61] = 0; // status 0: no highlight information
    let pack = nav_pack(&pci);
    let parsed = parse_pci(split_nav_pack(&pack).unwrap().pci).unwrap();
    assert!(parsed.highlight.is_none());

    let mut video_pack = pack.clone();
    video_pack[0x29] = 0xE0; // video PES instead of private stream 2
    assert!(split_nav_pack(&video_pack).is_none());
    assert!(split_nav_pack(&pack[..100]).is_none());
    assert!(parse_pci(&[0u8; 10]).is_none());
}
