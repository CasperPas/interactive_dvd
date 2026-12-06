//! User seeking: refusals, PGC position, targets across cells and angles.

mod common;

use common::{manifest_with_timeline, pgc_with_cells};
use dvd_core::manifest::{BlockMode, BlockType};
use dvd_core::vm::user_operations::uop;
use dvd_player::dvd::seek_guard::{
    SeekCell, SeekRefusal, SeekTarget, check, position, seek_cells, target_at, target_by,
};

fn cells() -> Vec<SeekCell> {
    vec![
        SeekCell {
            cell: 1,
            duration: 10.0,
        },
        SeekCell {
            cell: 2,
            duration: 20.0,
        },
        SeekCell {
            cell: 3,
            duration: 5.0,
        },
    ]
}

#[test]
fn seeks_are_refused_in_stills_over_menus_and_when_prohibited() {
    assert_eq!(check(false, true, false, 0, 5.0), Err(SeekRefusal::Still));
    assert_eq!(
        check(true, false, true, 0, 5.0),
        Err(SeekRefusal::ButtonsShown)
    );
    assert_eq!(
        check(false, false, false, 0, 5.0),
        Err(SeekRefusal::NotPlaying)
    );
    assert_eq!(
        check(false, false, true, 1 << uop::TIME_SEARCH, 5.0),
        Err(SeekRefusal::Prohibited)
    );
    assert_eq!(
        check(false, false, true, 1 << uop::FORWARD_SCAN, 5.0),
        Err(SeekRefusal::Prohibited)
    );
    assert_eq!(
        check(false, false, true, 1 << uop::FORWARD_SCAN, -5.0),
        Ok(())
    );
    assert_eq!(
        check(false, false, true, 1 << uop::BACKWARD_SCAN, -5.0),
        Err(SeekRefusal::Prohibited)
    );
    assert_eq!(check(false, false, true, 0, 5.0), Ok(()));
}

#[test]
fn position_counts_the_cells_before() {
    assert_eq!(position(&cells(), 2, 4.0), Some((14.0, 35.0)));
    assert_eq!(position(&cells(), 2, 99.0), Some((30.0, 35.0)));
    assert_eq!(position(&cells(), 7, 0.0), None);
}

#[test]
fn targets_cross_cell_boundaries() {
    assert_eq!(
        target_by(&cells(), 1, 8.0, 5.0),
        Some(SeekTarget {
            cell: 2,
            offset: 3.0
        })
    );
    assert_eq!(
        target_by(&cells(), 2, 3.0, -5.0),
        Some(SeekTarget {
            cell: 1,
            offset: 8.0
        })
    );
    assert_eq!(
        target_at(&cells(), -4.0),
        Some(SeekTarget {
            cell: 1,
            offset: 0.0
        })
    );
}

#[test]
fn a_seek_past_the_end_stays_inside_the_last_cell() {
    // Last cell 5 s: keep 1 s so it still ends through the normal stop.
    assert_eq!(
        target_at(&cells(), 1000.0),
        Some(SeekTarget {
            cell: 3,
            offset: 4.0
        })
    );
    let short = [SeekCell {
        cell: 1,
        duration: 1.0,
    }];
    assert_eq!(
        target_at(&short, 5.0),
        Some(SeekTarget {
            cell: 1,
            offset: 0.5
        })
    );
}

#[test]
fn an_angle_block_counts_once_as_the_playing_angle() {
    let m = manifest_with_timeline(&[
        ("vts1t/v1c1", 0.0, 10.0),
        ("vts1t/v1c2", 10.0, 30.0),
        ("vts1t/v1c3", 30.0, 52.0),
        ("vts1t/v1c4", 52.0, 60.0),
    ]);
    let pgc = pgc_with_cells(
        "vts1t",
        &[
            ("vts1t/v1c1", BlockMode::Normal, BlockType::None),
            ("vts1t/v1c2", BlockMode::First, BlockType::Angle),
            ("vts1t/v1c3", BlockMode::Last, BlockType::Angle),
            ("vts1t/v1c4", BlockMode::Normal, BlockType::None),
        ],
    );
    let first_angle = seek_cells(&m, &pgc, 1);
    assert_eq!(
        first_angle.iter().map(|c| c.cell).collect::<Vec<_>>(),
        [1, 2, 4]
    );
    let second_angle = seek_cells(&m, &pgc, 3);
    assert_eq!(
        second_angle.iter().map(|c| c.cell).collect::<Vec<_>>(),
        [1, 3, 4]
    );
    assert_eq!(second_angle[1].duration, 22.0);
}
