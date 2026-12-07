---
phase: 1
title: "Hidden processes and bundled lookup"
status: done
priority: P1
effort: "0.5d"
dependencies: []
---

# Phase 1: Hidden processes and bundled lookup

## Overview
Stop the flashing console windows and let the packer find an ffmpeg shipped beside it.

## Context
The release GUI has no console (`windows_subsystem = "windows"`), so Windows opens one for each console
child. Spawn sites: `ffmpeg_locator.rs` (encoder probe, `run_text`), `ffmpeg_process.rs` (`run_capture`,
`spawn`), and the CLI's `extract_probe.rs`, which also ignores the located ffprobe.

## Requirements
- Every child is started through one helper that sets `CREATE_NO_WINDOW` (`0x0800_0000`) on Windows, using the
  safe `std::os::windows::process::CommandExt`.
- Lookup order: explicit path, bundled, `PATH` (then Homebrew folders).
- Bundled folder, relative to the running program:
  Windows `ffmpeg/`; macOS app `../Helpers/ffmpeg/bin/`; macOS command line `ffmpeg/bin/`;
  Linux `../lib/interdvd/ffmpeg/bin/`.
- A bundled ffmpeg that fails to start is an error naming it; no silent fall back to `PATH`.

## Related Code Files
- Create: `crates/dvd-transcode/src/tool_command.rs` (helper), `bundled_ffmpeg.rs` (folders per OS)
- Modify: `ffmpeg_locator.rs` (279 lines: move the search code out), `ffmpeg_process.rs`, `lib.rs`
- Modify: `dvd-packer-cli/src/commands/extract_probe.rs`, `extract.rs`
- Modify: `dvd-packer-gui/src/panels/ffmpeg_status.rs`, `settings_store.rs`, `user_messages.rs`

## Implementation Steps
1. Add `tool_command(program) -> Command`; use it at all sites. A test scans the workspace sources and fails on
   any other `Command::new(` for a program.
2. Add the bundled lookup, taking the program folder as a parameter so it is testable.
3. Record the source (`Chosen`, `Bundled`, `System`) in `FfmpegTools`; show it in the ffmpeg row.
4. GUI: replace "Use ffmpeg from PATH" by "Use included ffmpeg" (clears the choice).
5. `run_capture` takes the cancel token: the child no longer receives the console's Ctrl-C itself.

## Success Criteria
- [x] GUI release pack on Windows: a window watcher (polling top-level windows of class
      `ConsoleWindowClass` / `CASCADIA_HOSTING_WINDOW_CLASS`) sees none; the same watcher does see them on the old build
      (evidence: release GUI, bundled ffmpeg, 56 s pack under the watcher: 0 console events; baseline build: 15 ffmpeg/ffprobe console events; Windows Terminal shows each console as a tab, so the watcher reads tab-title changes to `*.exe`)
- [x] CLI Ctrl-C in encode, probe and verify: exits, no ffmpeg left (release CLI, real CTRL_C_EVENT: each run ended with `Error: cancelled`, its ffmpeg/ffprobe child gone). `extract --probe`: see backlog
- [x] Lookup order unit tests; `cargo test`, clippy, fmt pass (249 passed, 0 failed; baseline 236; clippy 0 warnings; fmt clean)

## Risk Assessment
- Ctrl-C regression in the CLI. Signal: ffmpeg left after Ctrl-C. Response: fix the cancel path; do not drop the flag.
- Killing the GUI from outside still orphans ffmpeg (known backlog item, unchanged).
