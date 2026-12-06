//! Per-domain stream information: display aspect and output track numbers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::output_video::OverlayPlacement;

/// Matroska track numbers of one domain's streams, by physical stream
/// number. Empty in a navigation-only manifest; the muxer fills it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainTracks {
    pub audio: BTreeMap<u8, u32>,
    pub subpicture: BTreeMap<u8, u32>,
}

/// Facts about one domain that the VM needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainInfo {
    /// Video is 16:9 (picks the `wide`/`letterbox`/`panscan` subpicture stream).
    pub wide: bool,
    /// Menu domains: language code of each language unit, in table order
    /// (unit `n` is `menu_languages[n - 1]`). Empty for other domains.
    #[serde(default)]
    pub menu_languages: Vec<String>,
    /// Where the domain's frame sits in the output video; set by the packer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<OverlayPlacement>,
}
