//! Physical audio and subpicture streams from SPRM 1/2 and the PGC maps.

use super::events::{Action, StreamSelection};
use super::interpreter::Interpreter;
use super::registers::sprm;
use super::state::Domain;
use crate::manifest::SubpictureMapping;

impl Interpreter {
    /// Streams for the current PGC. A logical stream the PGC does not
    /// provide falls back to the first one it does (libdvdnav rule). The
    /// subpicture variant follows the domain aspect and SPRM 14's display
    /// mode (bits 9..8: 0 wide, 1 pan-scan, 2 letterbox). Subpictures are
    /// always visible in menus; in titles SPRM 2 bit 6 decides.
    ///
    /// Outside titles SPRM 1/2 do not apply: the spec leaves menu streams
    /// open, so this follows libdvdnav, which uses logical stream 0 there
    /// and physical stream 0 when the PGC lists none (menu PGCs often list
    /// no audio although their VOBs carry menu sound).
    pub fn stream_selection(&self) -> StreamSelection {
        let regs = &self.state.registers;
        let Some(pgc) = self.pgc() else {
            return StreamSelection {
                audio: None,
                subpicture: None,
                sub_visible: false,
            };
        };
        let in_title = self.state.location.domain == Domain::VtsTitle;
        let audio = if in_title {
            pgc.audio_map
                .get(&(regs.sprm(sprm::AUDIO) as u8))
                .or_else(|| pgc.audio_map.values().next())
                .copied()
        } else {
            Some(pgc.audio_map.get(&0).copied().unwrap_or(0))
        };

        let sp = regs.sprm(sprm::SUBPICTURE);
        let mapping = if in_title {
            pgc.subpicture_map
                .get(&((sp & 0x3f) as u8))
                .or_else(|| pgc.subpicture_map.values().next())
        } else {
            pgc.subpicture_map.get(&0)
        };
        let domain_id = self.domain_id();
        let wide = self
            .manifest
            .domains
            .get(&domain_id)
            .is_some_and(|d| d.wide);
        let display_mode = (regs.sprm(14) >> 8) & 3;
        let subpicture = mapping
            .map(|m: &SubpictureMapping| match (wide, display_mode) {
                (false, _) => m.four_by_three,
                (true, 0) => m.wide,
                (true, 1) => m.panscan,
                (true, _) => m.letterbox,
            })
            .or((!in_title).then_some(0));
        StreamSelection {
            audio,
            subpicture,
            sub_visible: !in_title || sp & 0x40 != 0,
        }
    }

    /// Domain id of the current location (`fp`, `vmgm`, `vts<n>m`, `vts<n>t`).
    pub fn domain_id(&self) -> String {
        let loc = &self.state.location;
        match loc.domain {
            Domain::FirstPlay => "fp".to_owned(),
            Domain::VmgMenu => "vmgm".to_owned(),
            Domain::VtsMenu => crate::manifest::vts_menu_domain(loc.vts),
            Domain::VtsTitle => crate::manifest::vts_title_domain(loc.vts),
        }
    }

    /// Emits `SelectStreams` when the selection differs from the last one sent.
    pub(super) fn emit_streams(&mut self) {
        let selection = self.stream_selection();
        if self.state.streams != Some(selection) {
            self.state.streams = Some(selection);
            self.emit(Action::SelectStreams(selection));
        }
    }
}
