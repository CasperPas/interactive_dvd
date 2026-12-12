//! User seeking: refusals, PGC position, targets across cells and angles.

mod common;

use common::{manifest_with_timeline, pgc_with_cells};
use dvd_core::manifest::{BlockMode, BlockType};
use dvd_player::dvd::seek_guard::{
    SeekCell, SeekRefusal, SeekScope, SeekTarget, check, position, seek_cells, target_at, target_by,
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
fn seeks_are_refused_in_stills_over_menus_and_when_not_playing() {
    assert_eq!(check(false, true, false), Err(SeekRefusal::Still));
    assert_eq!(check(true, false, true), Err(SeekRefusal::ButtonsShown));
    assert_eq!(check(false, false, false), Err(SeekRefusal::NotPlaying));
    assert_eq!(check(false, false, true), Ok(()));
}

#[test]
fn program_scope_limits_seek_cells_to_the_current_chapter() {
    let m = manifest_with_timeline(&[
        ("vts1t/v1c1", 0.0, 10.0),
        ("vts1t/v1c2", 10.0, 30.0),
        ("vts1t/v1c3", 30.0, 52.0),
        ("vts1t/v1c4", 52.0, 60.0),
    ]);
    let mut pgc = pgc_with_cells(
        "vts1t",
        &[
            ("vts1t/v1c1", BlockMode::Normal, BlockType::None),
            ("vts1t/v1c2", BlockMode::Normal, BlockType::None),
            ("vts1t/v1c3", BlockMode::Normal, BlockType::None),
            ("vts1t/v1c4", BlockMode::Normal, BlockType::None),
        ],
    );
    pgc.programs = vec![1, 3]; // chapter 1: cells 1-2, chapter 2: cells 3-4
    let whole = seek_cells(&m, &pgc, 3, 2, SeekScope::Pgc);
    assert_eq!(
        whole.iter().map(|c| c.cell).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    let chapter = seek_cells(&m, &pgc, 3, 2, SeekScope::Program);
    assert_eq!(chapter.iter().map(|c| c.cell).collect::<Vec<_>>(), [3, 4]);
    assert_eq!(position(&chapter, 4, 5.0), Some((27.0, 30.0)));
    let first = seek_cells(&m, &pgc, 1, 1, SeekScope::Program);
    assert_eq!(first.iter().map(|c| c.cell).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(SeekScope::Pgc.toggled(), SeekScope::Program);
    assert_eq!(SeekScope::Program.toggled(), SeekScope::Pgc);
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
    let first_angle = seek_cells(&m, &pgc, 1, 1, SeekScope::Pgc);
    assert_eq!(
        first_angle.iter().map(|c| c.cell).collect::<Vec<_>>(),
        [1, 2, 4]
    );
    let second_angle = seek_cells(&m, &pgc, 3, 1, SeekScope::Pgc);
    assert_eq!(
        second_angle.iter().map(|c| c.cell).collect::<Vec<_>>(),
        [1, 3, 4]
    );
    assert_eq!(second_angle[1].duration, 22.0);
}
