//! PES iteration, stream classification, padding, DSI decoding and the
//! PCI colour table / button groups, on hand-built packs.

mod common;

use common::vob_pack_builder::{HliSpec, NavSpec, nav_pack, pes_pack, spu_pack, video_pack};
use dvd_parser::vob::{
    ElementaryStream, PADDING_STREAM, pad_out_packet, parse_dsi, parse_pci, pes_packets,
    split_nav_pack,
};

#[test]
fn pes_packets_decode_ids_substreams_and_pts() {
    let pack = spu_pack(3, Some(0x1_2345_6789), &[0xAA; 10]);
    let packets: Vec<_> = pes_packets(&pack).collect();
    assert_eq!(packets.len(), 2, "subpicture packet plus padding");
    let spu = packets[0];
    assert_eq!((spu.stream_id, spu.substream), (0xBD, Some(0x23)));
    assert_eq!(spu.pts, Some(0x1_2345_6789));
    assert_eq!(spu.payload, &[0xAA; 10]);
    assert_eq!(spu.elementary_stream(), ElementaryStream::Subpicture(3));
    assert_eq!(packets[1].elementary_stream(), ElementaryStream::Padding);
    assert_eq!(packets[1].offset + packets[1].total_len, 2048);

    let ac3 = pes_pack(0xBD, Some(0x81), None, &[1, 2, 3]);
    assert_eq!(
        pes_packets(&ac3).next().unwrap().elementary_stream(),
        ElementaryStream::Ac3(1)
    );
    let video = video_pack(7);
    let v = pes_packets(&video).next().unwrap();
    assert_eq!(
        (v.elementary_stream(), v.pts),
        (ElementaryStream::Video(0), None)
    );
}

#[test]
fn nav_pack_iterates_past_system_header() {
    let nav = nav_pack(&NavSpec {
        sector: 5,
        vobu_start_ptm: 100,
        vobu_end_ptm: 200,
        vob_id: 2,
        cell_id: 3,
        hli: None,
    });
    let kinds: Vec<_> = pes_packets(&nav).map(|p| p.elementary_stream()).collect();
    assert_eq!(kinds, [ElementaryStream::Nav, ElementaryStream::Nav]);
}

#[test]
fn malformed_packs_end_iteration_without_panic() {
    let mut pack = video_pack(1);
    pack[18] = 0xFF; // declared length runs past the pack
    pack[19] = 0xFF;
    assert_eq!(pes_packets(&pack).count(), 0);
    assert_eq!(pes_packets(&[0u8; 100]).count(), 0);
    assert_eq!(pes_packets(&pack[..16]).count(), 0);
    let mut odd = spu_pack(0, Some(1), &[1]);
    odd[20] = 50; // PES header length beyond the packet
    assert!(pes_packets(&odd).next().unwrap().payload.is_empty());
}

#[test]
fn pad_out_packet_keeps_size_and_hides_data() {
    let mut pack = spu_pack(0, Some(90_000), &[0x55; 40]);
    let first = pes_packets(&pack).next().unwrap();
    let (offset, len) = (first.offset, first.total_len);
    pad_out_packet(&mut pack, offset, len);
    assert_eq!(pack.len(), 2048);
    let packets: Vec<_> = pes_packets(&pack).collect();
    assert_eq!(packets[0].stream_id, PADDING_STREAM);
    assert!(packets[0].payload.iter().all(|&b| b == 0xFF));
    pad_out_packet(&mut pack, 2040, 100); // out of range: ignored
}

#[test]
fn dsi_gives_ids_elapsed_time_ilvu_and_angles() {
    let mut pack = nav_pack(&NavSpec {
        sector: 1000,
        vobu_start_ptm: 0,
        vobu_end_ptm: 0,
        vob_id: 0x0102,
        cell_id: 7,
        hli: None,
    });
    let dsi = 0x407;
    pack[dsi + 8..dsi + 12].copy_from_slice(&42u32.to_be_bytes());
    pack[dsi + 0x1C..dsi + 0x20].copy_from_slice(&[0x00, 0x01, 0x02, 0xC3]);
    pack[dsi + 0x20..dsi + 0x22].copy_from_slice(&0x6000u16.to_be_bytes()); // ILVU, unit start
    pack[dsi + 0x22..dsi + 0x26].copy_from_slice(&99u32.to_be_bytes());
    pack[dsi + 0x26..dsi + 0x2A].copy_from_slice(&300u32.to_be_bytes());
    let agl = dsi + 0x20 + 148 + 6; // angle 2
    pack[agl..agl + 4].copy_from_slice(&0x8000_0010u32.to_be_bytes());
    pack[agl + 4..agl + 6].copy_from_slice(&12u16.to_be_bytes());
    let d = parse_dsi(split_nav_pack(&pack).unwrap().dsi).unwrap();
    assert_eq!(
        (d.nav_pack_sector, d.vobu_end_offset, d.vob_id, d.cell_id),
        (1000, 42, 0x0102, 7)
    );
    assert_eq!(
        (
            d.cell_elapsed.minutes,
            d.cell_elapsed.seconds,
            d.cell_elapsed.frames
        ),
        (1, 2, 3)
    );
    let i = d.interleaving;
    assert!(i.ilvu && i.unit_start && !i.preu && !i.unit_end);
    assert_eq!((i.ilvu_end_offset, i.next_ilvu_start), (99, 300));
    assert_eq!(d.angle_links[1], (0x8000_0010, 12));
    assert!(parse_dsi(&[0u8; 40]).is_none());
}

#[test]
fn pci_colour_table_groups_and_display_group() {
    let mut hli = HliSpec::new(1, 0, 1000);
    hli.group1_colors = [0x1234_5678, 0x9ABC_DEF0];
    let mut pack = nav_pack(&NavSpec {
        sector: 0,
        vobu_start_ptm: 0,
        vobu_end_ptm: 0,
        vob_id: 1,
        cell_id: 1,
        hli: Some(hli),
    });
    let pci = 0x2D;
    // Two groups: group 1 letterbox (2), group 2 normal (4); 18 buttons each.
    pack[pci + 0x6E..pci + 0x70].copy_from_slice(&0x2240u16.to_be_bytes());
    let second = pci + 0x8E + 18 * 18;
    pack[second] = 0x80 | (300 >> 4) as u8; // group-2 button 1: colour group 2, x0 = 300
    pack[second + 1] = ((300 & 0x0F) << 4) as u8;
    let hl = parse_pci(split_nav_pack(&pack).unwrap().pci)
        .unwrap()
        .highlight
        .unwrap();
    assert_eq!(hl.color_table[0], [0x1234_5678, 0x9ABC_DEF0]);
    assert_eq!((hl.group_count, hl.groups.len()), (2, 2));
    assert_eq!(hl.group_display_types[..2], [2, 4]);
    assert_eq!(hl.display_group(), 1);
    assert_eq!(hl.display_buttons()[0].color_group, 2);
    assert_eq!(hl.display_buttons()[0].x_start, 300);
    assert_eq!(hl.buttons, hl.groups[0], "group 1 stays in `buttons`");
    assert!(hl.same_content(&hl.clone()));
}
