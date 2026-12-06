//! Runs a scenario against the interpreter and collects trace lines.

use std::sync::Arc;

use super::scenario::{Scenario, ScenarioStep, Step};
use super::trace_line::{TraceLine, is_traced};
use crate::manifest::Manifest;
use crate::vm::{Domain, Event, Interpreter, Playback};

/// Cell/still ends a `wait-buttons` step may deliver before failing.
const WAIT_BUTTONS_LIMIT: usize = 64;
/// Cell/still ends a `wait-title` step may deliver before failing.
const WAIT_TITLE_LIMIT: usize = 256;

/// The trace of one run. A scenario with `for-each-button` yields one run
/// per button, labelled `<name>.b<n>`; otherwise one run labelled `<name>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRun {
    pub label: String,
    pub lines: Vec<TraceLine>,
    /// Why the run ended early (a wait that could not be met), if it did.
    pub error: Option<String>,
}

/// Runs `scenario` on a fresh VM per run, seeded with `seed`.
pub fn run_scenario(
    manifest: &Arc<Manifest>,
    scenario: &Scenario,
    seed: u64,
    with_registers: bool,
) -> Vec<TraceRun> {
    let new_runner = || Runner {
        vm: Interpreter::new(Arc::clone(manifest), seed),
        lines: Vec::new(),
        with_registers,
    };
    let steps = &scenario.steps;
    let Some(at) = steps.iter().position(|s| s.step == Step::ForEachButton) else {
        let mut runner = new_runner();
        let error = runner.run(steps).err();
        return vec![runner.finish(scenario.name.clone(), error)];
    };
    let (prefix, branch_line, suffix) = (&steps[..at], steps[at].line, &steps[at + 1..]);
    let mut probe = new_runner();
    if let Err(e) = probe.run(prefix) {
        return vec![probe.finish(scenario.name.clone(), Some(e))];
    }
    let count = probe.button_count();
    if count == 0 {
        let error = format!("line {branch_line}: for-each-button: no buttons shown");
        return vec![probe.finish(scenario.name.clone(), Some(error))];
    }
    (1..=count)
        .map(|b| {
            let mut runner = new_runner();
            let select = ScenarioStep {
                line: branch_line,
                step: Step::Event(Event::ButtonSelect(b)),
            };
            let result = runner
                .run(prefix)
                .and_then(|()| runner.run(std::slice::from_ref(&select)))
                .and_then(|()| runner.run(suffix));
            runner.finish(format!("{}.b{b}", scenario.name), result.err())
        })
        .collect()
}

struct Runner {
    vm: Interpreter,
    lines: Vec<TraceLine>,
    with_registers: bool,
}

impl Runner {
    fn finish(self, label: String, error: Option<String>) -> TraceRun {
        TraceRun {
            label,
            lines: self.lines,
            error,
        }
    }

    fn button_count(&self) -> u8 {
        let state = self.vm.state();
        state
            .buttons
            .and_then(|i| self.vm.manifest().button_sets.get(i))
            .map_or(0, |s| s.buttons.len().min(255) as u8)
    }

    fn feed(&mut self, event: Event) {
        for action in self.vm.step(event) {
            if is_traced(&action) {
                self.lines
                    .push(TraceLine::capture(&self.vm, self.with_registers));
            }
        }
    }

    fn run(&mut self, steps: &[ScenarioStep]) -> Result<(), String> {
        for s in steps {
            self.run_step(s.step)
                .map_err(|e| format!("line {}: {e}", s.line))?;
        }
        Ok(())
    }

    fn run_step(&mut self, step: Step) -> Result<(), String> {
        match step {
            Step::Event(e) => self.feed(e),
            Step::WaitCellEnd if self.vm.state().playback == Playback::Cell => {
                self.feed(Event::CellEnd)
            }
            Step::WaitStill if matches!(self.vm.state().playback, Playback::Still { .. }) => {
                self.feed(Event::StillEnd)
            }
            Step::WaitCellEnd | Step::WaitStill | Step::ForEachButton => {}
            Step::WaitButtons => self.advance_until(WAIT_BUTTONS_LIMIT, "button set", |vm| {
                vm.state().buttons.is_some()
            })?,
            Step::WaitTitle => self.advance_until(WAIT_TITLE_LIMIT, "title cell", |vm| {
                let s = vm.state();
                s.location.domain == Domain::VtsTitle && s.playback == Playback::Cell
            })?,
        }
        Ok(())
    }

    /// Ends cells and stills until `done` holds.
    fn advance_until(
        &mut self,
        limit: usize,
        what: &str,
        done: impl Fn(&Interpreter) -> bool,
    ) -> Result<(), String> {
        for _ in 0..limit {
            if done(&self.vm) {
                return Ok(());
            }
            match self.vm.state().playback {
                Playback::Cell => self.feed(Event::CellEnd),
                Playback::Still { .. } => self.feed(Event::StillEnd),
                Playback::Idle | Playback::Stopped => {
                    return Err(format!("stopped before a {what}"));
                }
            }
        }
        if done(&self.vm) {
            Ok(())
        } else {
            Err(format!("no {what} after {limit} cell/still ends"))
        }
    }
}
