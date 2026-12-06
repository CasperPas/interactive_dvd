//! Scripted input for verification: scenario scripts run against the live
//! player (real playback, real cell stops), live navigation traces in the
//! `dvd_core::trace` format, window captures and video screenshots.
//! Step reference: [`script_step`].

pub mod input_injection;
mod script_nav_waits;
pub mod script_runner;
pub mod script_step;
mod script_step_exec;
mod script_step_state;

use std::path::{Path, PathBuf};

pub use input_injection::{Completion, InputInjector, ScriptInput};
pub use script_runner::ScriptRunner;
pub use script_step::{Script, ScriptStep, parse_script};
pub use script_step_state::ScriptOutput;

/// Reads script files; a folder contributes its `*.txt` files, sorted.
pub fn load_scripts(paths: &[PathBuf]) -> Result<Vec<Script>, String> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(path)
                .map_err(|e| format!("cannot list {}: {e}", path.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt")))
                .collect();
            found.sort();
            files.extend(found);
        } else {
            files.push(path.clone());
        }
    }
    files.iter().map(|f| load_one(f)).collect()
}

fn load_one(path: &Path) -> Result<Script, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let name = path
        .file_stem()
        .map_or_else(|| "script".into(), |s| s.to_string_lossy());
    parse_script(&name, &text)
}
