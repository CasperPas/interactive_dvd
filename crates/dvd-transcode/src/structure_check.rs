//! The manifest check as far as it can run before anything is encoded:
//! structure options applied to the navigation manifest, then the final
//! validation's reference, chapter, link and first-play dry-run checks.
//!
//! The navigation manifest has no video track and its timeline is in
//! sectors; both are filled only by the pack, so they are stood in for
//! here. Button sets do not exist yet either, so a first play that reaches
//! a moving menu with buttons (and no still) can be reported as stuck; the
//! pack validates the finished manifest again with everything in place.

use std::collections::BTreeSet;

use dvd_core::manifest::{
    Manifest, StructureError, StructureOptions, TimelineUnit, ValidationContext, VideoInfo,
    apply_structure, build_navigation, validate,
};
use dvd_parser::Disc;

/// Outcome of the early check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StructureCheck {
    /// Keys of the PGCs the options remove.
    pub removed_pgcs: BTreeSet<String>,
    /// Problems the early validation found (empty when none).
    pub problems: Vec<String>,
}

/// Applies `options` to `disc`'s navigation manifest and checks the
/// result. An `Err` means the options themselves are invalid; the pack
/// would stop with the same error.
pub fn check_structure(
    disc: &Disc,
    options: &StructureOptions,
) -> Result<StructureCheck, StructureError> {
    let mut nav = build_navigation(disc);
    let removed_pgcs = apply_structure(&mut nav, options)?;
    Ok(StructureCheck {
        removed_pgcs,
        problems: check_navigation(&nav),
    })
}

/// Validation problems of a navigation manifest (structure options
/// already applied), without the checks only the finished pack can pass.
pub fn check_navigation(nav: &Manifest) -> Vec<String> {
    let mut m = nav.clone();
    // Sector ranges are as non-empty as the second ranges they become.
    m.timeline_unit = TimelineUnit::Seconds;
    m.video = Some(VideoInfo {
        track: 1,
        storage: [0, 0],
        dar: String::new(),
        standard: String::new(),
    });
    validate(&m, &ValidationContext::default())
}
