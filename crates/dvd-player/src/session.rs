//! One open file: how it plays (plain or interactive), its mpv state, and
//! the dispatch of commands and mpv events to the DVD runtime.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use dvd_core::manifest::OverlayPlacement;
use dvd_core::vm::Event;

use crate::container::{Detection, InteractiveBundle, OverlayImage, detect};
use crate::dvd::DvdRuntime;
use crate::dvd::track_selector::TrackSelector;
use crate::input::{PlayerCommand, PointerAction};
use crate::mpv::{MpvPlayer, PlayerEvent};
use crate::overlay::button_overlay::OverlayView;
use crate::plog;

/// How the open file plays.
#[derive(Debug)]
pub enum Mode {
    Plain,
    /// Interactive, waiting for mpv to load the file.
    Loading(Box<InteractiveBundle>),
    Interactive(Box<DvdRuntime>),
}

/// Settings that apply to every file opened.
#[derive(Debug, Clone, Default)]
pub struct SessionOptions {
    pub plain: bool,
    pub seed: u64,
    pub cell_end_dir: Option<PathBuf>,
}

/// The open file.
#[derive(Debug)]
pub struct Session {
    pub path: PathBuf,
    pub mode: Mode,
    /// Shown in the HUD (for example why menus are unavailable).
    pub notice: Option<String>,
    pub images: Arc<HashMap<String, OverlayImage>>,
    pub detection_time: Duration,
    pub time_pos: Option<f64>,
    pub duration: Option<f64>,
    pub paused: bool,
    pub display_size: (Option<i64>, Option<i64>),
    /// TrackNumbers in TrackEntry order (interactive files).
    track_numbers: Vec<u32>,
    options: SessionOptions,
}

impl Session {
    /// Detects the file kind and starts loading it into mpv.
    pub fn open(path: &Path, mpv: &MpvPlayer, options: &SessionOptions) -> Self {
        let (detection, detection_time) = if options.plain {
            (Detection::Plain, Duration::ZERO)
        } else {
            detect(path)
        };
        let ms = detection_time.as_secs_f64() * 1000.0;
        let (mode, notice, images) = match detection {
            Detection::Plain => (Mode::Plain, None, Arc::default()),
            Detection::Fallback { notice } => (Mode::Plain, Some(notice), Arc::default()),
            Detection::Interactive(bundle) => {
                let images = Arc::new(bundle.images.clone());
                (Mode::Loading(bundle), None, images)
            }
        };
        let kind = if matches!(mode, Mode::Loading(_)) {
            "interactive"
        } else {
            "plain"
        };
        plog!(
            "open",
            "{} -> {kind} (detection {ms:.1} ms){}",
            path.display(),
            notice
                .as_deref()
                .map(|n| format!("; {n}"))
                .unwrap_or_default()
        );
        mpv.load(path, matches!(mode, Mode::Loading(_)));
        Self {
            path: path.to_path_buf(),
            mode,
            notice,
            images,
            detection_time,
            time_pos: None,
            duration: None,
            paused: false,
            display_size: (None, None),
            track_numbers: Vec::new(),
            options: options.clone(),
        }
    }

    pub fn runtime(&self) -> Option<&DvdRuntime> {
        match &self.mode {
            Mode::Interactive(rt) => Some(rt),
            _ => None,
        }
    }

    pub fn runtime_mut(&mut self) -> Option<&mut DvdRuntime> {
        match &mut self.mode {
            Mode::Interactive(rt) => Some(rt),
            _ => None,
        }
    }

    pub fn on_player_event(&mut self, event: &PlayerEvent, mpv: &MpvPlayer) {
        match event {
            PlayerEvent::TimePos(_) | PlayerEvent::Paused(_) | PlayerEvent::EofReached(_) => {}
            PlayerEvent::TrackList(json) => {
                plog!("mpv", "track-list: {} byte(s) of JSON", json.len())
            }
            other => plog!("mpv", "{other:?}"),
        }
        match event {
            PlayerEvent::TrackList(json) => self.map_tracks(json, mpv),
            PlayerEvent::TimePos(t) => self.time_pos = *t,
            PlayerEvent::Duration(d) => self.duration = *d,
            PlayerEvent::Paused(p) => self.paused = *p,
            PlayerEvent::DisplaySize(w, h) => self.display_size = (*w, *h),
            PlayerEvent::FileLoaded => self.start_interactive(mpv),
            _ => {}
        }
        if let Some(rt) = self.runtime_mut() {
            rt.on_player_event(event, mpv);
        }
    }

    /// The file is loaded: map tracks and start the VM.
    fn start_interactive(&mut self, mpv: &MpvPlayer) {
        if !matches!(self.mode, Mode::Loading(_)) {
            return;
        }
        let Mode::Loading(bundle) = std::mem::replace(&mut self.mode, Mode::Plain) else {
            return;
        };
        self.track_numbers = bundle.track_numbers.clone();
        // The track list may still be empty here; `map_tracks` redoes this
        // whenever mpv updates it.
        let json = mpv.track_list_json().unwrap_or_else(|| "[]".to_owned());
        let tracks = TrackSelector::from_track_list(&json, &self.track_numbers).unwrap_or_default();
        let mut rt = DvdRuntime::new(
            Arc::clone(&bundle.manifest),
            self.options.seed,
            tracks,
            self.options.cell_end_dir.clone(),
        );
        plog!(
            "open",
            "interactive format {}: starting the VM",
            bundle.format_version
        );
        rt.start(mpv);
        self.mode = Mode::Interactive(Box::new(rt));
    }

    /// mpv's track list changed: map the manifest's tracks again.
    fn map_tracks(&mut self, json: &str, mpv: &MpvPlayer) {
        let numbers = std::mem::take(&mut self.track_numbers);
        if let Some(rt) = self.runtime_mut() {
            match TrackSelector::from_track_list(json, &numbers) {
                Ok(tracks) => rt.set_tracks(tracks, mpv),
                Err(e) => plog!("tracks", "cannot read mpv's track list: {e}"),
            }
        }
        self.track_numbers = numbers;
    }

    /// Runs due timers; returns when to tick again.
    pub fn tick(&mut self, now: Instant, mpv: &MpvPlayer) -> Option<Instant> {
        self.runtime_mut().and_then(|rt| rt.tick(now, mpv))
    }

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
                C::Open | C::ToggleFullscreen | C::ToggleHud | C::Quit => {}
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
