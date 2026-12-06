//! What the on-screen controls show of the disc: the streams and angles
//! the current PGC offers (for the track menus), chapter marks inside the
//! PGC and whether the seek bar may be used now.

use dvd_core::vm::Playback;
use dvd_core::vm::registers::sprm;

use super::runtime::DvdRuntime;
use super::seek_guard;
use super::track_selector::TrackKind;

/// One logical stream of the PGC and the mpv track that carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DvdStreamOption {
    /// Logical stream number (what SPRM 1/2 hold, `SetAudio`/`SetSubpicture` take).
    pub logical: u8,
    /// mpv track id, when the file has the track (left-out tracks have none).
    pub mpv_id: Option<i64>,
}

/// Streams and angles of the current PGC with the current choice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DvdStreamMenus {
    pub audio: Vec<DvdStreamOption>,
    pub audio_current: Option<u8>,
    pub subtitles: Vec<DvdStreamOption>,
    pub subtitle_current: u8,
    pub subtitles_on: bool,
    /// Angles of the current title (1 outside multi-angle titles).
    pub angles: u8,
    pub angle: u8,
}

impl DvdRuntime {
    /// Stream and angle choices for the track menus.
    pub fn stream_menus(&self) -> DvdStreamMenus {
        let regs = &self.vm.state().registers;
        let pgc = self.manifest.pgcs.get(&self.vm.state().location.pgc_key());
        let domain = pgc.map(|p| p.domain.as_str()).unwrap_or("");
        let tracks = self.manifest.tracks.get(domain);
        let wide = self.manifest.domains.get(domain).is_some_and(|d| d.wide);
        let audio: Vec<DvdStreamOption> = pgc
            .map(|p| {
                p.audio_map
                    .iter()
                    .map(|(&logical, physical)| DvdStreamOption {
                        logical,
                        mpv_id: tracks
                            .and_then(|t| t.audio.get(physical))
                            .and_then(|&n| self.tracks.id(TrackKind::Audio, n)),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let subtitles: Vec<DvdStreamOption> = pgc
            .map(|p| {
                p.subpicture_map
                    .iter()
                    .map(|(&logical, m)| {
                        let physical = if wide { m.wide } else { m.four_by_three };
                        DvdStreamOption {
                            logical,
                            mpv_id: tracks
                                .and_then(|t| t.subpicture.get(&physical))
                                .and_then(|&n| self.tracks.id(TrackKind::Sub, n)),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        // The VM plays the first stream the PGC offers when SPRM 1/2 name
        // one it lacks; the menus mark the stream actually used.
        let effective = |wanted: u8, offered: &[DvdStreamOption]| {
            if offered.iter().any(|o| o.logical == wanted) {
                Some(wanted)
            } else {
                offered.first().map(|o| o.logical)
            }
        };
        let sp = regs.sprm(sprm::SUBPICTURE);
        let audio_current = effective(regs.sprm(sprm::AUDIO) as u8, &audio);
        let subtitle_current = effective((sp & 0x3f) as u8, &subtitles).unwrap_or(0);
        let ttn = usize::from(regs.sprm(sprm::TTN));
        let angles = ttn
            .checked_sub(1)
            .and_then(|i| self.manifest.titles.get(i))
            .map_or(1, |t| t.angles.max(1));
        DvdStreamMenus {
            audio,
            audio_current,
            subtitles,
            subtitle_current,
            subtitles_on: sp & 0x40 != 0,
            angles,
            angle: (regs.sprm(sprm::ANGLE) as u8).clamp(1, angles),
        }
    }

    /// Program starts inside the current PGC, in seconds from its start
    /// (the first program, at 0, is left out): the seek bar's chapter marks.
    pub fn chapter_marks(&self) -> Vec<f64> {
        let cell = self.vm.state().location.cell;
        let Some(pgc) = self.manifest.pgcs.get(&self.vm.state().location.pgc_key()) else {
            return Vec::new();
        };
        let cells = seek_guard::seek_cells(&self.manifest, pgc, cell);
        pgc.programs
            .iter()
            .skip(1)
            .filter_map(|&first| seek_guard::position(&cells, first, 0.0).map(|(t, _)| t))
            .collect()
    }

    /// True when a user seek would be accepted now (no buttons, no still,
    /// a cell playing, time search allowed by the PGC).
    pub fn seek_allowed(&self) -> bool {
        let state = self.vm.state();
        let in_still = matches!(state.playback, Playback::Still { .. });
        let playing = state.playback == Playback::Cell && !self.clock.ended();
        let uops = self
            .manifest
            .pgcs
            .get(&state.location.pgc_key())
            .map_or(0, |p| p.uops);
        seek_guard::check(state.buttons.is_some(), in_still, playing, uops, 1.0).is_ok()
    }

    /// True while a menu is on screen (buttons shown or a menu domain):
    /// scrubbing is locked then.
    pub fn menu_active(&self) -> bool {
        use dvd_core::vm::Domain;
        let state = self.vm.state();
        state.buttons.is_some()
            || matches!(state.location.domain, Domain::VmgMenu | Domain::VtsMenu)
    }
}
