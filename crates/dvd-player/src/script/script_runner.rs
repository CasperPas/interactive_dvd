//! Runs scripts against the live player, one run at a time, and writes a
//! navigation trace per run.
//!
//! Runs follow `dvd_core::trace::run_scenario`: without `for-each-button` a
//! script is one run labelled by its name; with it, the steps before it run
//! once to count the buttons shown (no trace), then one run per button `b`
//! (`<name>.b<b>`) replays them, selects `b` and runs the rest.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use dvd_core::trace::Step;
use dvd_core::vm::Event;

use super::script_step::{Script, ScriptLine, ScriptStep};
use super::script_step_exec::{StepContext, execute};
use super::script_step_state::{Progress, ScriptOutput, StepState};
use crate::mpv::MpvPlayer;
use crate::plog;
use crate::session::{Mode, Session};

#[derive(Debug)]
struct Run {
    /// `None` for the button-counting pass of a `for-each-button` script.
    label: Option<String>,
    script: String,
    steps: Vec<ScriptLine>,
    next: usize,
    state: Option<StepState>,
    /// Steps after `for-each-button`, kept for the per-button runs.
    branch: Option<(usize, Vec<ScriptLine>)>,
}

/// Scripted input for the whole session.
#[derive(Debug)]
pub struct ScriptRunner {
    pending: VecDeque<Script>,
    runs: VecDeque<Run>,
    trace_dir: Option<PathBuf>,
    capture_dir: PathBuf,
    finished: bool,
}

impl ScriptRunner {
    pub fn new(scripts: Vec<Script>, trace_dir: Option<PathBuf>, capture_dir: PathBuf) -> Self {
        Self {
            pending: scripts.into(),
            runs: VecDeque::new(),
            trace_dir,
            capture_dir,
            finished: false,
        }
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Advances the current run as far as it can go now.
    pub fn tick(
        &mut self,
        session: &mut Session,
        mpv: &MpvPlayer,
        now: Instant,
    ) -> Vec<ScriptOutput> {
        let mut out = Vec::new();
        if self.finished || matches!(session.mode, Mode::Loading(_)) || session.duration.is_none() {
            return out;
        }
        for _ in 0..256 {
            if self.runs.is_empty() && !self.plan_next() {
                self.finished = true;
                plog!("script", "all scripts done");
                break;
            }
            let run = self.runs.front_mut().expect("planned run");
            if run.next == 0 && run.state.is_none() {
                plog!(
                    "script",
                    "run {}",
                    run.label.as_deref().unwrap_or("(counting buttons)")
                );
                let starts = run
                    .steps
                    .first()
                    .is_some_and(|l| l.step == ScriptStep::Nav(Step::Event(Event::Start)));
                if let Some(rt) = session.runtime_mut() {
                    // Like the CLI runner: every scenario run gets a fresh VM.
                    if starts {
                        rt.reset(mpv);
                    }
                    rt.begin_trace();
                }
            }
            let Some(line) = run.steps.get(run.next).cloned() else {
                self.finish_run(session, None);
                continue;
            };
            let mut cx = StepContext {
                session,
                mpv,
                now,
                capture_dir: self.capture_dir.clone(),
                run_label: run
                    .label
                    .clone()
                    .unwrap_or_else(|| format!("{}.count", run.script)),
                out: &mut out,
            };
            match execute(&line.step, &mut run.state, &mut cx) {
                Progress::Done => {
                    run.next += 1;
                    run.state = None;
                }
                Progress::Pending => break,
                Progress::Failed(e) => {
                    let message = format!("line {}: {e}", line.line);
                    self.finish_run(session, Some(message));
                }
            }
            if !out.is_empty() {
                break;
            }
        }
        out
    }

    /// Turns the next script into runs; false when none is left.
    fn plan_next(&mut self) -> bool {
        let Some(script) = self.pending.pop_front() else {
            return false;
        };
        let branch_at = script
            .steps
            .iter()
            .position(|s| s.step == ScriptStep::Nav(Step::ForEachButton));
        let run = match branch_at {
            None => Run {
                label: Some(script.name.clone()),
                script: script.name,
                steps: script.steps,
                next: 0,
                state: None,
                branch: None,
            },
            Some(at) => Run {
                label: None,
                script: script.name,
                steps: script.steps[..at].to_vec(),
                next: 0,
                state: None,
                branch: Some((script.steps[at].line, script.steps[at + 1..].to_vec())),
            },
        };
        self.runs.push_back(run);
        true
    }

    /// Ends the front run: writes its trace, or plans the per-button runs.
    fn finish_run(&mut self, session: &mut Session, error: Option<String>) {
        let Some(run) = self.runs.pop_front() else {
            return;
        };
        let lines = session
            .runtime_mut()
            .map(|rt| rt.take_trace())
            .unwrap_or_default();
        let count = session.runtime().map_or(0, |rt| rt.button_count());
        match (&run.label, run.branch, &error) {
            (None, Some((line, suffix)), None) if count > 0 => {
                for b in (1..=count).rev() {
                    let mut steps = run.steps.clone();
                    steps.push(ScriptLine {
                        line,
                        step: ScriptStep::Nav(Step::Event(Event::ButtonSelect(b))),
                    });
                    steps.extend(suffix.iter().cloned());
                    self.runs.push_front(Run {
                        label: Some(format!("{}.b{b}", run.script)),
                        script: run.script.clone(),
                        steps,
                        next: 0,
                        state: None,
                        branch: None,
                    });
                }
                return;
            }
            (None, _, _) => {
                let why = error.unwrap_or_else(|| "for-each-button: no buttons shown".to_owned());
                self.write_trace(&run.script, &lines);
                plog!("script", "{}: ended early: {why}", run.script);
                return;
            }
            _ => {}
        }
        let label = run.label.unwrap_or_default();
        self.write_trace(&label, &lines);
        if let Some(e) = error {
            plog!("script", "{label}: ended early: {e}");
        }
    }

    fn write_trace(&self, label: &str, lines: &[dvd_core::trace::TraceLine]) {
        let Some(dir) = &self.trace_dir else { return };
        let path = dir.join(format!("{label}.jsonl"));
        match write_jsonl(&path, lines) {
            Ok(()) => plog!(
                "trace",
                "{label}: {} line(s) -> {}",
                lines.len(),
                path.display()
            ),
            Err(e) => plog!("trace", "{label}: cannot write {}: {e}", path.display()),
        }
    }
}

fn write_jsonl(path: &Path, lines: &[dvd_core::trace::TraceLine]) -> std::io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    for line in lines {
        line.write_jsonl(&mut out)?;
    }
    out.flush()
}
