//! Structure options of a pack: titles and PGCs left out, and a new target
//! for first play. Applied to the navigation manifest before encoding, so
//! cells that only skipped PGCs play are never encoded.
//!
//! - A skipped title keeps its number (JumpTT numbering must not shift) but
//!   loses its chapters and is marked `skipped`; the PGCs carrying its
//!   chapters are removed unless a kept title uses them too.
//! - A skipped PGC is removed. A PGC that carries chapters of a kept title
//!   cannot be skipped on its own (skip the title instead).
//! - Links (`next`, `prev`, `goup`) to removed PGCs are cleared.
//! - A first-play target replaces the first-play PGC's commands with one
//!   jump to the target.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::first_play_target::FirstPlayTarget;
use super::pgc::{Pgc, PlaybackMode};
use super::{FIRST_PLAY_KEY, Manifest};
use crate::vm::VmCommand;

/// What to leave out and where first play goes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureOptions {
    /// Disc title numbers (TTN) to leave out.
    #[serde(default)]
    pub skip_titles: Vec<u8>,
    /// Manifest PGC keys to leave out.
    #[serde(default)]
    pub skip_pgcs: Vec<String>,
    /// New first-play target; `None` keeps the disc's own first play.
    #[serde(default)]
    pub first_play: Option<FirstPlayTarget>,
}

impl StructureOptions {
    /// True when nothing is changed.
    pub fn is_empty(&self) -> bool {
        self.skip_titles.is_empty() && self.skip_pgcs.is_empty() && self.first_play.is_none()
    }
}

/// Why structure options could not be applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StructureError {
    #[error("title {0} does not exist")]
    NoSuchTitle(u8),
    #[error("PGC {0:?} does not exist or cannot be skipped")]
    NoSuchPgc(String),
    #[error("PGC {pgc:?} carries chapters of title {ttn}; skip the title instead")]
    PgcCarriesChapters { pgc: String, ttn: u8 },
    #[error("first-play target {0:?} does not exist in the pack")]
    BadFirstPlay(FirstPlayTarget),
}

/// Applies `opts` to `m`; returns the keys of the removed PGCs.
pub fn apply_structure(
    m: &mut Manifest,
    opts: &StructureOptions,
) -> Result<BTreeSet<String>, StructureError> {
    let skipped: BTreeSet<u8> = opts.skip_titles.iter().copied().collect();
    if let Some(&ttn) = skipped
        .iter()
        .find(|&&t| t == 0 || usize::from(t) > m.titles.len())
    {
        return Err(StructureError::NoSuchTitle(ttn));
    }
    let kept_chapter_pgcs: BTreeSet<&String> = m
        .titles
        .iter()
        .filter(|t| !skipped.contains(&t.ttn))
        .flat_map(|t| t.ptt.iter().map(|p| &p.pgc))
        .collect();
    let mut removed: BTreeSet<String> = BTreeSet::new();
    for key in &opts.skip_pgcs {
        if key == FIRST_PLAY_KEY || !m.pgcs.contains_key(key) {
            return Err(StructureError::NoSuchPgc(key.clone()));
        }
        if let Some(t) = m
            .titles
            .iter()
            .filter(|t| !skipped.contains(&t.ttn))
            .find(|t| t.ptt.iter().any(|p| &p.pgc == key))
        {
            return Err(StructureError::PgcCarriesChapters {
                pgc: key.clone(),
                ttn: t.ttn,
            });
        }
        removed.insert(key.clone());
    }
    for t in m.titles.iter().filter(|t| skipped.contains(&t.ttn)) {
        let own = t.ptt.iter().map(|p| &p.pgc);
        removed.extend(own.filter(|k| !kept_chapter_pgcs.contains(k)).cloned());
    }
    for t in m.titles.iter_mut().filter(|t| skipped.contains(&t.ttn)) {
        t.ptt.clear();
        t.skipped = true;
    }
    m.pgcs.retain(|k, _| !removed.contains(k));
    for pgc in m.pgcs.values_mut() {
        for link in [&mut pgc.next, &mut pgc.prev, &mut pgc.goup] {
            if link.as_ref().is_some_and(|l| removed.contains(l)) {
                *link = None;
            }
        }
    }
    if let Some(target) = opts.first_play {
        retarget_first_play(m, target)?;
    }
    Ok(removed)
}

/// Replaces the first-play PGC by one that only jumps to `target`.
fn retarget_first_play(m: &mut Manifest, target: FirstPlayTarget) -> Result<(), StructureError> {
    let entry_menu = |domain: &str, menu: u8| {
        m.pgcs
            .values()
            .any(|p| p.domain == domain && p.entry == Some(super::pgc::PgcEntry::Menu(menu)))
    };
    let exists = match target {
        FirstPlayTarget::Title { ttn } => usize::from(ttn)
            .checked_sub(1)
            .and_then(|i| m.titles.get(i))
            .is_some_and(|t| !t.skipped && !t.ptt.is_empty()),
        FirstPlayTarget::VmgMenu { menu } => entry_menu("vmgm", menu),
        FirstPlayTarget::VtsMenu { vts, menu } => entry_menu(&super::vts_menu_domain(vts), menu),
        FirstPlayTarget::VmgPgc { pgcn } => m
            .pgcs
            .values()
            .any(|p| p.domain == "vmgm" && p.number == pgcn),
    };
    if !exists {
        return Err(StructureError::BadFirstPlay(target));
    }
    m.pgcs
        .insert(FIRST_PLAY_KEY.to_owned(), jump_pgc(target.command()));
    m.first_play_pgc = Some(FIRST_PLAY_KEY.to_owned());
    Ok(())
}

/// A first-play PGC without cells whose only command is `jump`.
fn jump_pgc(jump: VmCommand) -> Pgc {
    Pgc {
        number: 0,
        domain: FIRST_PLAY_KEY.to_owned(),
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
        programs: Vec::new(),
        pre: vec![jump],
        post: Vec::new(),
        cell_cmds: Vec::new(),
        cells: Vec::new(),
    }
}
