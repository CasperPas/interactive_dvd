//! Every child process of the workspace is started through `tool_command`,
//! which hides its console window. A `Command::new(` anywhere else would open
//! a console window on Windows and escape the cancel path.

use std::fs;
use std::path::{Path, PathBuf};

/// Recursively collects the `.rs` files under `dir`, skipping build output.
fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("readable source folder") {
        let path = entry.expect("readable entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// True when `needle` occurs in `line` not as the tail of a longer
/// identifier (`VmCommand::new(` is not a process).
fn has_standalone(line: &str, needle: &str) -> bool {
    line.match_indices(needle).any(|(at, _)| {
        line[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

#[test]
fn every_child_process_starts_through_tool_command() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_sources(&crates, &mut files);
    assert!(files.len() > 20, "found only {} sources", files.len());
    // Built from parts so this file does not match its own pattern.
    let needle = ["Command", "::new("].concat();
    let allowed = Path::new("src").join("tool_command.rs");
    let mut offenders = Vec::new();
    for file in &files {
        if file.ends_with(&allowed) {
            continue;
        }
        let text = fs::read_to_string(file).expect("readable source");
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if has_standalone(line, &needle) {
                offenders.push(format!("{}:{}", file.display(), n + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "child processes started without tool_command:\n{}",
        offenders.join("\n")
    );
}
