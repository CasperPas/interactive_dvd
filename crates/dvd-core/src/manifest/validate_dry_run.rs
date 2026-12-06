//! VM dry run of a manifest: start at first play and feed cell and still
//! ends until playback reaches something a viewer can see and act on.

use super::Manifest;
use crate::vm::{Action, Event, Interpreter};

/// Cell or still ends fed before the run counts as stuck.
const STEP_LIMIT: usize = 512;

/// Runs the VM from first play. Succeeds at the first still, button set or
/// cell of a title domain; fails when playback stops first, when a played
/// cell has no timeline entry, or after [`STEP_LIMIT`] steps.
pub(super) fn dry_run(m: &Manifest) -> Result<(), String> {
    let mut vm = Interpreter::new(m.clone(), 0);
    let mut actions = vm.step(Event::Start);
    for _ in 0..STEP_LIMIT {
        let mut next = None;
        for action in &actions {
            match action {
                Action::PlayCell { cell_ref, .. } => {
                    if !m.timeline.contains_key(cell_ref) {
                        return Err(format!("plays {cell_ref}, which has no timeline entry"));
                    }
                    if is_title_cell(cell_ref) {
                        return Ok(());
                    }
                    next = Some(Event::CellEnd);
                }
                Action::Still(_) | Action::ShowButtons { .. } => return Ok(()),
                Action::Stop => return Err("playback stopped before a title or menu".into()),
                Action::HideButtons | Action::SelectStreams(_) => {}
            }
        }
        match next {
            Some(event) => actions = vm.step(event),
            None => return Err("the VM waits without playing anything".into()),
        }
    }
    Err(format!("no title or menu after {STEP_LIMIT} cells"))
}

/// True for timeline units of a title domain (`vts<n>t/...`).
fn is_title_cell(cell_ref: &str) -> bool {
    let domain = cell_ref.split('/').next().unwrap_or_default();
    domain.starts_with("vts") && domain.ends_with('t')
}
