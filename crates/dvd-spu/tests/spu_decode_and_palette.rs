//! SPU control parsing, 2-bit RLE decoding with both fields, clamping to
//! the frame, malformed input, and palette conversion.

mod common;

use common::spu_unit;
use dvd_parser::model::PaletteEntry;
use dvd_spu::palette::{rgb_palette, rgba, ycrcb_to_rgb};
use dvd_spu::spu_unit::parse_control;
use dvd_spu::{DecodedSpu, SpuError};

/// 70 x 4 test pattern: long runs (4-nibble codes), short runs, all codes.
fn rows() -> Vec<Vec<u8>> {
    (0..4u8)
        .map(|y| {
            (0..70u8)
                .map(|x| match x {
                    0..=1 => y % 4,
                    2..=9 => 1,
                    10..=29 => 2,
                    30..=69 => (3 + y) % 4,
                    _ => 0,
                })
                .collect()
        })
        .collect()
}

#[test]
fn control_sequence_fields() {
    let unit = spu_unit(&rows(), 100, 50, 0x3210, 0xF870);
    let c = parse_control(&unit).unwrap();
    assert_eq!(
        (c.area.x1, c.area.y1, c.area.x2, c.area.y2),
        (100, 50, 169, 53)
    );
    assert_eq!(c.colors, [0, 1, 2, 3]);
    assert_eq!(c.contrast, [0, 7, 8, 15]);
    assert_eq!(
        (c.start_delay, c.stop_delay, c.forced),
        (Some(0), None, false)
    );
}

#[test]
fn rle_decodes_both_fields_exactly() {
    let rows = rows();
    let spu = DecodedSpu::decode(&spu_unit(&rows, 100, 50, 0x3210, 0xFFFF), 720, 480).unwrap();
    assert_eq!((spu.x, spu.y, spu.width, spu.height), (100, 50, 70, 4));
    let expected: Vec<u8> = rows.concat();
    assert_eq!(spu.codes, expected);
    assert_eq!(spu.code_at(100 + 12, 50), Some(2));
    assert_eq!(spu.code_at(99, 50), None);
}

#[test]
fn output_is_clamped_to_the_frame() {
    let rows = rows();
    let spu = DecodedSpu::decode(&spu_unit(&rows, 690, 478, 0x3210, 0xFFFF), 720, 480).unwrap();
    assert_eq!((spu.width, spu.height), (30, 2));
    assert_eq!(spu.codes.len(), 60);
    assert_eq!(&spu.codes[..30], &rows[0][..30]);
    let off = DecodedSpu::decode(&spu_unit(&rows, 800, 10, 0, 0), 720, 480).unwrap();
    assert_eq!((off.width, off.codes.len()), (0, 0));
}

#[test]
fn malformed_units_fail_without_panic() {
    let unit = spu_unit(&rows(), 0, 0, 0, 0);
    for cut in 0..unit.len() {
        let _ = DecodedSpu::decode(&unit[..cut], 720, 480);
    }
    let mut looped = unit.clone();
    let dcsq = u16::from_be_bytes([unit[2], unit[3]]) as usize;
    looped[dcsq + 2..dcsq + 4].copy_from_slice(&0u16.to_be_bytes()); // points backwards
    assert!(
        parse_control(&looped).is_ok(),
        "a backwards link ends the chain"
    );
    let mut bad_offsets = unit.clone();
    let n = bad_offsets.len();
    bad_offsets[n - 5..n - 1].copy_from_slice(&[0xFF, 0xF0, 0xFF, 0xF0]);
    let spu = DecodedSpu::decode(&bad_offsets, 720, 480).unwrap();
    assert!(
        spu.codes.iter().all(|&c| c == 0),
        "RLE beyond the unit decodes to nothing"
    );
    assert!(matches!(
        parse_control(&[0, 4, 0, 0]),
        Err(SpuError::Truncated(_))
    ));
    let mut no_area = vec![0, 9, 0, 4, 0, 0, 0, 4, 0xFF];
    no_area[1] = 9;
    assert!(matches!(parse_control(&no_area), Err(SpuError::Missing(_))));
}

#[test]
fn palette_is_video_range_bt601() {
    assert_eq!(ycrcb_to_rgb(16, 128, 128), [0, 0, 0]);
    assert_eq!(ycrcb_to_rgb(235, 128, 128), [255, 255, 255]);
    assert_eq!(ycrcb_to_rgb(81, 240, 90), [254, 0, 0]); // studio-range red
    let entries = [PaletteEntry {
        y: 235,
        cr: 128,
        cb: 128,
    }];
    let p = rgb_palette(&entries);
    assert_eq!((p[0], p[1]), ([255, 255, 255], [0, 0, 0]));
    assert_eq!(rgba(&p, 0, 15), [255, 255, 255, 255]);
    assert_eq!(rgba(&p, 0, 8)[3], 136);
}
