//! The runtime: owns the VM, applies its actions to mpv and feeds it the
//! events that playback produces.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dvd_core::manifest::Manifest;
use dvd_core::trace::{TraceLine, is_traced};
use dvd_core::vm::{Action, Event, Interpreter, Playback, StillTime};

use super::cell_clock::{CellClock, CellSpan, CellStart};
use super::track_selector::{TrackChoice, TrackSelector};
use crate::mpv::MpvPlayer;
use crate::plog;

/// Events processed per input before the rest is dropped (guards against
/// runtime/VM feedback loops; the VM has its own per-event step budget).
const EVENT_BUDGET: usize = 64;

/// The button set on screen as the overlay draws it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverlayState {
    pub set: Option<usize>,
    pub selected: u8,
    /// The selected button shows its activated image.
    pub activated: bool,
}

/// Counters for logs and scripted waits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RuntimeStats {
    pub cells_started: u64,
    pub cell_ends: u64,
    pub events: u64,
}

/// A snapshot for the HUD's debug line.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeStatus {
    pub location: String,
    pub cell_time: Option<f64>,
    pub still: Option<u8>,
    pub stopped: bool,
    /// `(elapsed, total)` seconds in the PGC.
    pub pgc_position: Option<(f64, f64)>,
}

/// VM plus mpv translation for one interactive file.
#[derive(Debug)]
pub struct DvdRuntime {
    pub(super) vm: Interpreter,
    pub(super) manifest: Arc<Manifest>,
    pub(super) clock: CellClock,
    pub(super) tracks: TrackSelector,
    pub(super) applied_tracks: Option<TrackChoice>,
    pub(super) overlay: OverlayState,
    pub(super) still_deadline: Option<Instant>,
    /// The cell's video ended early; its end is due at this time.
    pub(super) held_end: Option<Instant>,
    /// SPRM 9 value the timer was armed with, and when it runs out.
    pub(super) nav_timer: Option<(u16, Instant)>,
    /// When the activated-button image has been shown long enough.
    pub(super) activation_due: Option<Instant>,
    /// Playback time not yet given to the VM's counter registers.
    pub(super) counter_carry: Duration,
    pub(super) last_tick: Option<Instant>,
    pub(super) mpv_end: Option<f64>,
    /// A cell played outside the VM (cell-end check); its end is not fed.
    pub(super) detached: bool,
    pub(super) queue: VecDeque<Event>,
    pub(super) trace: Option<Vec<TraceLine>>,
    pub(super) stats: RuntimeStats,
    pub(super) cell_end_dir: Option<PathBuf>,
    pub(super) seed: u64,
    /// Track selection was deferred until the pending seek restarts playback.
    pub(super) tracks_pending: bool,
    /// A seek was given to mpv and playback has not restarted since.
    pub(super) seek_in_flight: bool,
    /// The file time of a seek held back until the one in flight restarts.
    pub(super) seek_queued: Option<f64>,
    /// The cell start's seek restarts playback: unpause then (if still playing).
    pub(super) resume_after_seek: bool,
}

impl DvdRuntime {
    pub fn new(
        manifest: Arc<Manifest>,
        seed: u64,
        tracks: TrackSelector,
        cell_end_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            vm: Interpreter::new(Arc::clone(&manifest), seed),
            manifest,
            clock: CellClock::default(),
            tracks,
            applied_tracks: None,
            overlay: OverlayState::default(),
            still_deadline: None,
            held_end: None,
            nav_timer: None,
            activation_due: None,
            counter_carry: Duration::ZERO,
            last_tick: None,
            mpv_end: None,
            detached: false,
            queue: VecDeque::new(),
            trace: None,
            stats: RuntimeStats::default(),
            cell_end_dir,
            seed,
            tracks_pending: false,
            seek_in_flight: false,
            seek_queued: None,
            resume_after_seek: false,
        }
    }

    /// Selects the video track and runs first play.
    pub fn start(&mut self, mpv: &MpvPlayer) {
        self.select_video(mpv);
        self.feed(Event::Start, mpv);
    }

    /// A fresh VM, as if the disc were inserted again (scripted runs start
    /// from the same state as the CLI's); mpv pauses until `Start`.
    pub fn reset(&mut self, mpv: &MpvPlayer) {
        self.vm = Interpreter::new(Arc::clone(&self.manifest), self.seed);
        self.clock.clear();
        self.overlay = OverlayState::default();
        self.still_deadline = None;
        self.held_end = None;
        self.nav_timer = None;
        self.activation_due = None;
        self.counter_carry = Duration::ZERO;
        self.last_tick = None;
        self.detached = false;
        self.queue.clear();
        self.tracks_pending = false;
        self.seek_in_flight = false;
        self.seek_queued = None;
        self.resume_after_seek = false;
        mpv.set_pause(true);
    }

    pub fn vm(&self) -> &Interpreter {
        &self.vm
    }

    pub fn manifest(&self) -> &Arc<Manifest> {
        &self.manifest
    }

    pub fn overlay(&self) -> OverlayState {
        self.overlay
    }

    pub fn stats(&self) -> RuntimeStats {
        self.stats
    }

    /// Starts collecting trace lines (replacing any collected so far).
    pub fn begin_trace(&mut self) {
        self.trace = Some(Vec::new());
    }

    pub fn take_trace(&mut self) -> Vec<TraceLine> {
        self.trace.take().unwrap_or_default()
    }

    /// Feeds `event` and everything it triggers to the VM.
    pub fn feed(&mut self, event: Event, mpv: &MpvPlayer) {
        self.queue.push_back(event);
        let mut budget = EVENT_BUDGET;
        while let Some(e) = self.queue.pop_front() {
            if budget == 0 {
                plog!(
                    "runtime",
                    "event budget spent; dropping {e:?} and {} more",
                    self.queue.len()
                );
                self.queue.clear();
                break;
            }
            budget -= 1;
            self.step(e, mpv);
        }
        self.after_events(mpv);
    }

    fn step(&mut self, event: Event, mpv: &MpvPlayer) {
        self.stats.events += 1;
        let actions = self.vm.step(event);
        plog!("vm", "{event:?} -> {actions:?}");
        // As the CLI trace: one line (state after the event) per traced action.
        if let Some(trace) = &mut self.trace {
            let traced = actions.iter().filter(|a| is_traced(a)).count();
            trace.extend((0..traced).map(|_| TraceLine::capture(&self.vm, false)));
        }
        // A cell start selects tracks itself (see `play_cell`): its stream
        // choice is applied at the restart of its seek.
        let starts_cell = actions.iter().any(|a| matches!(a, Action::PlayCell { .. }));
        for action in actions {
            if !(starts_cell && matches!(action, Action::SelectStreams(_))) {
                self.apply(action, mpv);
            }
        }
    }

    fn apply(&mut self, action: Action, mpv: &MpvPlayer) {
        match action {
            Action::PlayCell {
                cell_ref,
                start_offset,
            } => self.play_cell(&cell_ref, start_offset, mpv),
            Action::Still(time) => {
                self.still_deadline = match time {
                    StillTime::Seconds(s) => {
                        Some(Instant::now() + Duration::from_secs(u64::from(s)))
                    }
                    StillTime::Infinite => None,
                };
            }
            Action::ShowButtons { set, selected } => {
                self.overlay = OverlayState {
                    set: Some(set),
                    selected,
                    activated: false,
                };
            }
            Action::HideButtons => self.overlay = OverlayState::default(),
            Action::SelectStreams(_) => self.apply_tracks(mpv),
            Action::Stop => {
                mpv.set_pause(true);
                self.clock.clear();
                self.resume_after_seek = false;
                self.still_deadline = None;
                self.held_end = None;
                self.overlay = OverlayState::default();
            }
        }
    }

    fn play_cell(&mut self, cell_ref: &str, offset_ms: u32, mpv: &MpvPlayer) {
        let Some(range) = self.manifest.timeline.get(cell_ref) else {
            plog!(
                "runtime",
                "cell {cell_ref} is not in the timeline; treating it as ended"
            );
            self.queue.push_back(Event::CellEnd);
            return;
        };
        let span = CellSpan {
            cell_ref: cell_ref.to_owned(),
            start: range.start,
            end: range.end,
        };
        self.stats.cells_started += 1;
        self.still_deadline = None;
        self.held_end = None;
        self.detached = false;
        let start = self.clock.begin(span, f64::from(offset_ms) / 1000.0);
        match start {
            CellStart::Seek { to, stop_at } => {
                // Stay paused until the seek restarts playback: the cell's
                // tracks are applied then, and so is the resume (see
                // `on_playback_restart`).
                self.set_end(Some(stop_at), mpv);
                mpv.set_pause(true);
                self.issue_seek(to, mpv);
                self.apply_tracks(mpv);
                self.resume_after_seek = true;
            }
            CellStart::Continue { stop_at } => {
                self.set_end(Some(stop_at), mpv);
                self.apply_tracks(mpv);
            }
        }
    }

    /// Seeks mpv to `to` on the file timeline. A seek asked for while another
    /// is still in flight waits for its restart: mpv would supersede or
    /// interleave the two, and the decoder then starts from a non-keyframe
    /// ("Could not find ref with POC").
    pub(super) fn issue_seek(&mut self, to: f64, mpv: &MpvPlayer) {
        if self.seek_in_flight {
            self.seek_queued = Some(to);
        } else {
            self.seek_in_flight = true;
            mpv.seek_exact(to);
        }
    }

    pub(super) fn set_end(&mut self, end: Option<f64>, mpv: &MpvPlayer) {
        if self.mpv_end != end {
            mpv.set_end(end);
            self.mpv_end = end;
        }
    }

    /// After the VM settled: navigation timer, play-through, pause when the
    /// VM holds a still or stopped.
    fn after_events(&mut self, mpv: &MpvPlayer) {
        self.update_nav_timer();
        if self.vm.state().playback == Playback::Cell && !self.clock.ended() {
            let next = self.lookahead();
            if let Some(stop) = self.clock.set_play_through(next) {
                self.set_end(Some(stop), mpv);
            }
        } else if !mpv.paused() {
            mpv.set_pause(true);
        }
    }

    /// The cell the VM plays next when the current one ends, if it goes
    /// there directly from its start (no still, no stop in between).
    ///
    /// `None` also while a counter register or the navigation timer runs:
    /// the VM may then decide differently at the real cell end, so mpv must
    /// stop there instead of showing the start of a wrongly predicted cell.
    pub(super) fn lookahead(&self) -> Option<CellSpan> {
        if self.vm.state().registers.is_time_dependent() {
            return None;
        }
        let mut probe = self.vm.clone();
        for action in probe.step(Event::CellEnd) {
            match action {
                Action::PlayCell {
                    cell_ref,
                    start_offset: 0,
                } => {
                    let r = self.manifest.timeline.get(&cell_ref)?;
                    return Some(CellSpan {
                        cell_ref,
                        start: r.start,
                        end: r.end,
                    });
                }
                Action::PlayCell { .. } | Action::Still(_) | Action::Stop => return None,
                _ => {}
            }
        }
        None
    }
}
