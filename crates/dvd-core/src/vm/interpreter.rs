//! The interpreter: `step(Event) -> Vec<Action>`.
//!
//! Pure and event-driven: no I/O, clock or player. Internally each event
//! starts a [`Flow`] that is advanced until the VM has to wait for the
//! runtime (a cell plays, a still is held) or stops. Behaviour follows the
//! DVD-Video VM as libdvdnav implements it (behavioural reference only);
//! where libdvdnav diverges from or extends the spec, the code path says so.

use std::sync::Arc;

use super::events::{Action, Event};
use super::state::{Playback, VmState};
use crate::manifest::{Manifest, Pgc};

/// Steps evaluated for one event before the VM gives up and stops; guards
/// against discs (or manifests) whose links loop without playing a cell.
const FLOW_BUDGET: usize = 10_000;

/// Work allowed for one event: every flow step and every command of every
/// list run on its behalf takes one unit. When it runs out the VM stops,
/// as when the flow budget runs out, so a crafted manifest cannot keep the
/// caller (the player's UI thread) busy for long.
const EVENT_BUDGET: usize = 1_000_000;

/// Internal continuation of the state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    /// Run the current PGC's pre-commands, then its first program (or a
    /// randomly chosen one for random/shuffle PGCs).
    PlayPgc,
    /// Same, but continue at program `pg` (title/chapter jumps).
    PlayPgcAt(u8),
    /// Play the first cell of the current program.
    PlayProgram,
    /// Play the current cell; entering an angle block picks the cell of the
    /// current angle (SPRM 3).
    PlayCell {
        offset: u32,
    },
    /// Play exactly the current cell (resume, angle change).
    PlayCellExact {
        offset: u32,
    },
    /// The cell and its still are done: cell command, then the next cell.
    CellPost,
    /// Advance to the cell after the current one.
    NextCell,
    /// Switch to PGC `n` of the current domain and table, then `PlayPgc`.
    GotoPgc(u16),
    /// The PGC is done: post-commands, then the `next` PGC.
    PgcPost,
    /// Wait for the next event.
    Wait,
    Stop,
}

/// The DVD navigation VM bound to one manifest.
#[derive(Debug, Clone)]
pub struct Interpreter {
    pub(super) manifest: Arc<Manifest>,
    pub(super) state: VmState,
    pub(super) out: Vec<Action>,
    /// What is left of [`EVENT_BUDGET`] for the event being processed.
    pub(super) budget: usize,
    /// Transport search (time search, chapter skip) ignores the PGC's
    /// UOP mask when set; every other user operation still follows it.
    pub(super) ignore_search_uops: bool,
}

impl Interpreter {
    /// A VM in the idle state; `seed` drives random/shuffle PGCs and `rnd`.
    pub fn new(manifest: impl Into<Arc<Manifest>>, seed: u64) -> Self {
        Self {
            manifest: manifest.into(),
            state: VmState::new(seed),
            out: Vec::new(),
            budget: EVENT_BUDGET,
            ignore_search_uops: false,
        }
    }

    /// Lets transport search ignore the current PGC's user-operation
    /// prohibitions: time search (UOP 5) and chapter skip (UOP 6/7)
    /// then work even where the disc forbids them, as in libdvdnav.
    /// Menu calls, resume, buttons, pause and stream changes still
    /// follow the mask. Off by default, so trace runs and manifest
    /// validation keep the spec behaviour.
    pub fn set_ignore_search_uops(&mut self, ignore: bool) {
        self.ignore_search_uops = ignore;
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn state(&self) -> &VmState {
        &self.state
    }

    /// Records the position inside the playing cell (runtime unit), used to
    /// save resume information and to switch angles at the same offset.
    pub fn set_cell_offset(&mut self, offset: u32) {
        self.state.cell_offset = offset;
    }

    /// Advances the clock of counter-mode GPRMs by `seconds` of playback.
    pub fn advance_time(&mut self, seconds: u32) {
        self.state.registers.advance_time(seconds);
    }

    /// Feeds one event and returns the actions the runtime must perform.
    pub fn step(&mut self, event: Event) -> Vec<Action> {
        self.budget = EVENT_BUDGET;
        let flow = match event {
            Event::Start => self.start(),
            _ if self.state.playback == Playback::Idle => Flow::Wait,
            _ if self.state.playback == Playback::Stopped => Flow::Wait,
            Event::CellEnd => self.cell_end(),
            Event::StillEnd => self.still_end(),
            Event::NavTimerExpired => self.nav_timer_expired(),
            Event::ButtonSelect(n) => self.select_button(n),
            Event::ButtonActivate => self.activate_button(),
            Event::Direction(d) => self.move_selection(d),
            Event::MenuCall(menu) => self.menu_call(menu),
            Event::Resume => self.resume_from_menu(),
            Event::NextChapter => self.next_chapter(),
            Event::PrevChapter => self.prev_chapter(),
            Event::SetAngle(n) => self.change_angle(n),
            Event::SetAudio(n) => self.change_audio(n),
            Event::SetSubpicture(n) => self.change_subpicture(n),
            Event::ButtonSetChanged(set) => self.button_set_changed(set),
            Event::TimeSearch { cell, offset } => self.time_search(cell, offset),
        };
        self.run(flow);
        std::mem::take(&mut self.out)
    }

    /// Advances `flow` until the VM waits or stops.
    pub(super) fn run(&mut self, mut flow: Flow) {
        for _ in 0..FLOW_BUDGET {
            let Some(left) = self.budget.checked_sub(1) else {
                break;
            };
            self.budget = left;
            flow = match flow {
                Flow::PlayPgc => self.play_pgc(None),
                Flow::PlayPgcAt(pg) => self.play_pgc(Some(pg)),
                Flow::PlayProgram => self.play_program(),
                Flow::PlayCell { offset } => self.play_cell(offset, true),
                Flow::PlayCellExact { offset } => self.play_cell(offset, false),
                Flow::CellPost => self.cell_post(),
                Flow::NextCell => self.next_cell(),
                Flow::GotoPgc(n) => {
                    self.state.location.pgcn = n;
                    Flow::PlayPgc
                }
                Flow::PgcPost => self.pgc_post(),
                Flow::Wait => return,
                Flow::Stop => {
                    self.stop();
                    return;
                }
            };
        }
        self.stop();
    }

    fn start(&mut self) -> Flow {
        let seed = self.state.rng.clone();
        self.state = VmState::new(0);
        self.state.rng = seed;
        self.jump_first_play()
    }

    pub(super) fn stop(&mut self) {
        if self.state.playback != Playback::Stopped {
            self.state.playback = Playback::Stopped;
            self.hide_buttons();
            self.out.push(Action::Stop);
        }
    }

    pub(super) fn emit(&mut self, action: Action) {
        self.out.push(action);
    }

    /// The current PGC, if the location names one that exists.
    pub(super) fn pgc(&self) -> Option<&Pgc> {
        self.manifest.pgcs.get(&self.state.location.pgc_key())
    }

    /// A shared handle on the manifest: a PGC borrowed through it (see
    /// [`Self::pgc_in`]) stays usable while the state changes, without
    /// copying the PGC on every step.
    pub(super) fn shared_manifest(&self) -> Arc<Manifest> {
        Arc::clone(&self.manifest)
    }

    /// The current PGC in `manifest` (from [`Self::shared_manifest`]).
    pub(super) fn pgc_in<'m>(&self, manifest: &'m Manifest) -> Option<&'m Pgc> {
        manifest.pgcs.get(&self.state.location.pgc_key())
    }

    /// True when the current PGC prohibits user operation `uop`.
    pub(super) fn prohibited(&self, uop: u32) -> bool {
        self.pgc().is_some_and(|p| p.uops & (1 << uop) != 0)
    }

    /// [`Self::prohibited`] for transport search operations, honouring
    /// the [`Self::set_ignore_search_uops`] opt-in.
    pub(super) fn search_prohibited(&self, uop: u32) -> bool {
        !self.ignore_search_uops && self.prohibited(uop)
    }
}
