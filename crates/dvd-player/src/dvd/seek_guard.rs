//! User seeking inside the current PGC — or, when the seek scope is a
//! chapter, inside the current program only.
//!
//! A user seek moves along the chosen cells laid end to end (an angle block
//! counts once, as the angle being played) and never leaves that range. It is
//! refused while buttons are on screen, during a still, and when no cell
//! is playing (ended or stopped). The PGC's UOP mask does not refuse
//! seeks: like libdvdnav, the player always allows transport search.

use clap::ValueEnum;
use dvd_core::manifest::{BlockMode, BlockType, Manifest, Pgc};
use serde::{Deserialize, Serialize};

/// The range a user seek (and the seek bar) covers: the whole PGC — on
/// most discs the whole title — or only the current chapter (program).
/// Remembered in the player settings; `--seek-scope` overrides it for
/// one run, and the HUD button (or C) toggles it while watching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum SeekScope {
    /// The current PGC (usually the whole title).
    #[default]
    Pgc,
    /// Only the current chapter (program) inside the PGC.
    Program,
}

impl SeekScope {
    /// The other scope.
    pub fn toggled(self) -> Self {
        match self {
            Self::Pgc => Self::Program,
            Self::Program => Self::Pgc,
        }
    }

    /// Short label for the HUD toggle button.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pgc => "Seek: Title",
            Self::Program => "Seek: Chapter",
        }
    }
}

/// Seconds kept before the PGC end when a seek overshoots it, so the last
/// cell still ends through the normal stop.
const END_KEEP: f64 = 1.0;

/// One cell a seek can land in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeekCell {
    /// 1-based cell number in the PGC.
    pub cell: u8,
    pub duration: f64,
}

/// Where a seek lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeekTarget {
    pub cell: u8,
    /// Seconds into the cell.
    pub offset: f64,
}

/// Why a seek is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeekRefusal {
    ButtonsShown,
    Still,
    NotPlaying,
}

/// The seekable cells of `pgc`, given the cell playing now (for angles):
/// every cell for [`SeekScope::Pgc`], or only the current program's cells
/// (`program` is 1-based) for [`SeekScope::Program`].
pub fn seek_cells(
    manifest: &Manifest,
    pgc: &Pgc,
    current_cell: u8,
    program: u8,
    scope: SeekScope,
) -> Vec<SeekCell> {
    let duration = |n: u8| {
        let cell = &pgc.cells[usize::from(n) - 1];
        manifest
            .timeline
            .get(&cell.cell_ref)
            .map_or(0.0, |r| (r.end - r.start).max(0.0))
    };
    let (first, past_last) = match scope {
        SeekScope::Pgc => (1u8, pgc.cells.len() as u8 + 1),
        SeekScope::Program => {
            let first = program
                .checked_sub(1)
                .and_then(|i| pgc.programs.get(usize::from(i)))
                .copied()
                .unwrap_or(1);
            let past_last = pgc
                .programs
                .get(usize::from(program))
                .copied()
                .unwrap_or(pgc.cells.len() as u8 + 1);
            (first, past_last)
        }
    };
    let mut out = Vec::new();
    let mut block_first: Option<u8> = None;
    for (i, c) in pgc
        .cells
        .iter()
        .enumerate()
        .skip(first.saturating_sub(1) as usize)
    {
        if (i as u8 + 1) >= past_last {
            break;
        }
        let n = (i + 1) as u8;
        let in_block = c.block_type == BlockType::Angle && c.block_mode != BlockMode::Normal;
        if !in_block {
            block_first = None;
            out.push(SeekCell {
                cell: n,
                duration: duration(n),
            });
            continue;
        }
        if c.block_mode == BlockMode::First {
            block_first = Some(n);
            out.push(SeekCell {
                cell: n,
                duration: duration(n),
            });
        }
        // The block appears once: as the playing angle when it is current.
        if n == current_cell
            && block_first.is_some()
            && let Some(last) = out.last_mut()
        {
            *last = SeekCell {
                cell: n,
                duration: duration(n),
            };
        }
    }
    out
}

/// Checks the rules that refuse a seek.
pub fn check(buttons_shown: bool, in_still: bool, playing: bool) -> Result<(), SeekRefusal> {
    if in_still {
        Err(SeekRefusal::Still)
    } else if buttons_shown {
        Err(SeekRefusal::ButtonsShown)
    } else if !playing {
        Err(SeekRefusal::NotPlaying)
    } else {
        Ok(())
    }
}

/// `(elapsed, total)` seconds of the PGC at `relative` seconds into `cell`.
pub fn position(cells: &[SeekCell], cell: u8, relative: f64) -> Option<(f64, f64)> {
    let index = cells.iter().position(|c| c.cell == cell)?;
    let before: f64 = cells[..index].iter().map(|c| c.duration).sum();
    let total = cells.iter().map(|c| c.duration).sum();
    Some((before + relative.clamp(0.0, cells[index].duration), total))
}

/// The target `delta` seconds from `relative` seconds into `cell`.
pub fn target_by(cells: &[SeekCell], cell: u8, relative: f64, delta: f64) -> Option<SeekTarget> {
    let (elapsed, _) = position(cells, cell, relative)?;
    target_at(cells, elapsed + delta)
}

/// The target at `pgc_time` seconds from the PGC start, clamped inside it.
pub fn target_at(cells: &[SeekCell], pgc_time: f64) -> Option<SeekTarget> {
    let total: f64 = cells.iter().map(|c| c.duration).sum();
    let last = cells.iter().rev().find(|c| c.duration > 0.0)?;
    let limit = (total - END_KEEP.min(last.duration / 2.0)).max(0.0);
    let mut t = pgc_time.clamp(0.0, limit);
    for c in cells {
        if t < c.duration || c.cell == last.cell {
            return Some(SeekTarget {
                cell: c.cell,
                offset: t.min(c.duration),
            });
        }
        t -= c.duration;
    }
    None
}
