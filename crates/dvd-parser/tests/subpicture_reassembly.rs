//! SPU reassembly across packs, per stream, with incomplete and undersized
//! units dropped.

mod common;

use common::vob_pack_builder::{spu_pack, video_pack};
use dvd_parser::vob::{SpuAssembler, pes_packets};

fn feed(asm: &mut SpuAssembler, pack: &[u8]) -> Vec<(u8, u64, Vec<u8>)> {
    pes_packets(pack)
        .filter_map(|p| asm.push(&p))
        .map(|u| (u.stream, u.pts, u.data))
        .collect()
}

#[test]
fn units_span_packs_and_streams_stay_apart() {
    let mut asm = SpuAssembler::new();
    let mut unit = vec![0x00, 0x0A, 0x00, 0x04];
    unit.extend([1, 2, 3, 4, 5, 6]);
    assert!(feed(&mut asm, &spu_pack(0, Some(500), &unit[..4])).is_empty());
    assert!(feed(&mut asm, &spu_pack(1, Some(600), &[0x00, 0x04, 0x00, 0x04])).len() == 1);
    assert!(feed(&mut asm, &video_pack(0)).is_empty());
    let done = feed(
        &mut asm,
        &spu_pack(0, None, &[&unit[4..], &[9, 9][..]].concat()),
    );
    assert_eq!(
        done,
        [(0, 500, unit)],
        "extra bytes after the declared size are cut"
    );
    assert_eq!(asm.dropped, 0);
}

#[test]
fn incomplete_and_undersized_units_are_dropped() {
    let mut asm = SpuAssembler::new();
    feed(&mut asm, &spu_pack(2, Some(1), &[0x00, 0x20, 0x00, 0x04]));
    // A new unit starts before the first one is complete.
    let out = feed(
        &mut asm,
        &spu_pack(2, Some(2), &[0x00, 0x05, 0x00, 0x04, 0x77]),
    );
    assert_eq!(out, [(2, 2, vec![0x00, 0x05, 0x00, 0x04, 0x77])]);
    assert!(feed(&mut asm, &spu_pack(2, Some(3), &[0x00, 0x02])).is_empty());
    assert!(
        feed(&mut asm, &spu_pack(2, None, &[1, 2, 3])).is_empty(),
        "no unit open"
    );
    assert_eq!(asm.dropped, 2);
}
