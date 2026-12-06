//! Player commands and pointer gestures applied to the open file: through
//! the DVD runtime for interactive files, as mpv commands otherwise.

use dvd_core::manifest::OverlayPlacement;
use dvd_core::vm::Event;

use crate::input::keymap::TrackKind;
use crate::input::{PlayerCommand, PointerAction};
use crate::mpv::MpvPlayer;
use crate::overlay::button_overlay::OverlayView;
use crate::plog;
use crate::session::Session;

impl Session {
    /// Applies a player command (app-level ones are handled by the app).
    pub fn command(&mut self, command: PlayerCommand, mpv: &MpvPlayer) {
        use PlayerCommand as C;
        if let Some(rt) = self.runtime_mut() {
            match command {
                C::TogglePause => rt.toggle_pause(mpv),
                C::SeekBy(d) => log_refusal(rt.seek_by(d, mpv)),
                C::SeekTo(t) => log_refusal(rt.seek_to(t, mpv)),
                C::Activate => rt.activate(mpv),
                C::Vm(e) => rt.user_event(e, mpv),
                C::NextChapter => rt.user_event(Event::NextChapter, mpv),
                C::PrevChapter => rt.user_event(Event::PrevChapter, mpv),
                C::CycleAudio => rt.cycle_audio(mpv),
                C::CycleSubtitle => rt.cycle_subtitle(mpv),
                C::CycleAngle => rt.cycle_angle(mpv),
                // DVD streams change through the VM (`Vm` events); volume
                // and window commands belong to the app.
                _ => {}
            }
            return;
        }
        let seek = |t: String, how: &str| mpv.command(&["seek", &t, how]);
        match command {
            C::TogglePause => mpv.command(&["cycle", "pause"]),
            C::SeekBy(d) => seek(format!("{d}"), "relative"),
            C::SeekTo(t) => seek(format!("{t}"), "absolute"),
            C::NextChapter => mpv.command(&["add", "chapter", "1"]),
            C::PrevChapter => mpv.command(&["add", "chapter", "-1"]),
            C::CycleAudio => mpv.command(&["cycle", "aid"]),
            C::CycleSubtitle => mpv.command(&["cycle", "sid"]),
            C::SelectTrack(kind, id) => match kind {
                TrackKind::Audio => mpv.set_track("aid", id),
                TrackKind::Sub => mpv.set_track("sid", id),
                TrackKind::Video => mpv.set_track("vid", id),
            },
            _ => {}
        }
    }

    /// Applies a pointer gesture on a menu button.
    pub fn pointer(&mut self, action: PointerAction, mpv: &MpvPlayer) {
        let Some(rt) = self.runtime_mut() else { return };
        match action {
            PointerAction::Select(n) => rt.user_event(Event::ButtonSelect(n), mpv),
            PointerAction::SelectAndActivate(n) => {
                if rt.overlay().selected != n {
                    rt.user_event(Event::ButtonSelect(n), mpv);
                }
                // Selecting an auto-action button may already have left the menu.
                let o = rt.overlay();
                if o.set.is_some() && o.selected == n {
                    rt.activate(mpv);
                }
            }
        }
    }

    /// The button set to draw, if any.
    pub fn overlay_view(&self) -> Option<OverlayView<'_>> {
        let rt = self.runtime()?;
        let state = rt.overlay();
        let manifest = rt.manifest();
        let set = manifest.button_sets.get(state.set?)?;
        let domain = set.cell_ref.split('/').next().unwrap_or("");
        let storage = manifest.video.as_ref().map_or([720, 480], |v| v.storage);
        let placement = manifest
            .domains
            .get(domain)
            .and_then(|d| d.overlay)
            .unwrap_or_else(|| OverlayPlacement::identity(storage[0], storage[1]));
        Some(OverlayView {
            set,
            selected: state.selected,
            activated: state.activated,
            placement,
        })
    }
}

fn log_refusal(result: Result<(), crate::dvd::seek_guard::SeekRefusal>) {
    if let Err(why) = result {
        plog!("seek", "refused: {why:?}");
    }
}
