//! The interactive manifest (`manifest.json`, format 1.1).
//!
//! Keys used throughout:
//! - domain ids: `fp` (first play), `vmgm`, `vts<n>m` (title set `n` menus),
//!   `vts<n>t` (title set `n` titles);
//! - PGC keys: `fp`, `vmgm/lu<l>/pgc<p>`, `vts<n>m/lu<l>/pgc<p>` (menu PGC
//!   `p` of language unit `l`, both 1-based), `vts<n>t/pgc<p>`;
//! - timeline unit keys: `<domain>/v<VOB ID>c<Cell ID>`, where first-play
//!   cells use the `vmgm` domain (they live in `VIDEO_TS.VOB`).
//!
//! [`build_navigation`] fills the navigation part from a parsed disc alone;
//! the timeline then stays in sector units and `tracks`/`button_sets` stay
//! empty until the packer measures and muxes the output.
//! [`apply_structure`] applies the packer's structure options (skipped
//! titles/PGCs, retargeted first play), [`finalize`] adds the measured
//! timeline, track numbers, button sets and output geometry, and
//! [`validate`] checks the result before it is written (readers check what
//! they load with [`validate_contents`]).

mod build_navigation;
mod build_navigation_pgc;
mod button_set;
mod finalize;
mod first_play_target;
mod output_video;
mod pgc;
mod structure_options;
mod timeline;
mod title;
mod tracks;
mod validate;
mod validate_dry_run;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use build_navigation::build_navigation;
pub use button_set::{Button, ButtonNav, ButtonSet};
pub use finalize::{FinalizeInputs, finalize};
pub use first_play_target::FirstPlayTarget;
pub use output_video::{OverlayPlacement, VideoInfo};
pub use pgc::{BlockMode, BlockType, Cell, Pgc, PgcEntry, PlaybackMode, SubpictureMapping};
pub use structure_options::{StructureError, StructureOptions, apply_structure};
pub use timeline::{TimelineRange, TimelineUnit, timeline_key};
pub use title::{PartOfTitle, Title};
pub use tracks::{DomainInfo, DomainTracks};
pub use validate::{ValidationContext, validate, validate_contents};

/// Format version written into every manifest.
pub const FORMAT_VERSION: &str = "1.1";

/// PGC key of the first-play PGC.
pub const FIRST_PLAY_KEY: &str = "fp";

/// The whole manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format_version: String,
    pub timeline_unit: TimelineUnit,
    /// The output video track; `None` in a navigation-only manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoInfo>,
    /// Key of the first-play PGC, `None` when the disc has none.
    pub first_play_pgc: Option<String>,
    pub timeline: BTreeMap<String, TimelineRange>,
    pub tracks: BTreeMap<String, DomainTracks>,
    pub domains: BTreeMap<String, DomainInfo>,
    /// Disc titles: title `n` is `titles[n - 1]`.
    pub titles: Vec<Title>,
    pub pgcs: BTreeMap<String, Pgc>,
    pub button_sets: Vec<ButtonSet>,
    /// Parental masks of the first PTL_MAIT country: `parental_masks[l - 1]`
    /// holds level `l`'s masks, index 0 for the VMG, `n` for title set `n`.
    #[serde(default)]
    pub parental_masks: Vec<Vec<u16>>,
}

impl Manifest {
    /// An empty manifest in sector units.
    pub fn empty() -> Self {
        Self {
            format_version: FORMAT_VERSION.to_owned(),
            timeline_unit: TimelineUnit::Sectors,
            video: None,
            first_play_pgc: None,
            timeline: BTreeMap::new(),
            tracks: BTreeMap::new(),
            domains: BTreeMap::new(),
            titles: Vec::new(),
            pgcs: BTreeMap::new(),
            button_sets: Vec::new(),
            parental_masks: Vec::new(),
        }
    }
}

/// Domain id of title set `vts`'s menus.
pub fn vts_menu_domain(vts: u8) -> String {
    format!("vts{vts}m")
}

/// Domain id of title set `vts`'s titles.
pub fn vts_title_domain(vts: u8) -> String {
    format!("vts{vts}t")
}

/// Key of menu PGC `pgcn` in language unit `lu` of a menu domain.
pub fn menu_pgc_key(domain: &str, lu: u8, pgcn: u16) -> String {
    format!("{domain}/lu{lu}/pgc{pgcn}")
}

/// Key of title PGC `pgcn` of title set `vts`.
pub fn title_pgc_key(vts: u8, pgcn: u16) -> String {
    format!("{}/pgc{pgcn}", vts_title_domain(vts))
}
