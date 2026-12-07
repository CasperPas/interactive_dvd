//! Track selection: manifest tracks of the playing cell's domain and the
//! VM's stream choice, mapped to mpv track ids.

use super::runtime::DvdRuntime;
use super::track_selector::TrackSelector;
use crate::mpv::MpvPlayer;
use crate::plog;

impl DvdRuntime {
    /// mpv's track list changed: select tracks through the new mapping.
    pub fn set_tracks(&mut self, tracks: TrackSelector, mpv: &MpvPlayer) {
        if tracks == self.tracks {
            return;
        }
        self.tracks = tracks;
        self.applied_tracks = None;
        self.select_video(mpv);
        self.apply_tracks(mpv);
    }

    /// Selects the manifest's video track once mpv lists it.
    pub(super) fn select_video(&self, mpv: &MpvPlayer) {
        if let Some(id) = self.tracks.video(&self.manifest) {
            mpv.set_track("vid", Some(id));
        }
    }

    /// Selects mpv tracks for the playing cell's domain and the VM's streams.
    pub(super) fn apply_tracks(&mut self, mpv: &MpvPlayer) {
        let Some(span) = self.clock.current() else {
            return;
        };
        let choice = self
            .tracks
            .choose(&self.manifest, span.domain(), &self.vm.stream_selection());
        if self.applied_tracks != Some(choice) {
            plog!(
                "tracks",
                "{} {:?} -> {choice:?}",
                span.domain(),
                self.vm.stream_selection()
            );
            mpv.set_track("aid", choice.audio);
            mpv.set_track("sid", choice.sub);
            mpv.set_forced_subs_only(choice.forced_only);
            self.applied_tracks = Some(choice);
        }
    }
}
