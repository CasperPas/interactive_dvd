# Backlog

Open issues that do not block the phase they were found in.

## Phase 1: hidden processes and bundled lookup

- **`extract --probe` Ctrl-C not seen on a live ffprobe.** The Ctrl-C ended the run with `Error: cancelled`, but in the sample the probe child had already exited when the process list was read. The kill path is the same `run_capture` used by the other stages (verified there), so this is a test-coverage gap. Re-test on a disc whose segments take longer to probe.
- **Ctrl-C not delivered when the CLI is started from a background Git Bash task.** In that setup the CLI ignored a real CTRL_C_EVENT (its handler never ran) and finished the pack. The same CLI started from PowerShell took the cancel path. Cause not confirmed (most likely an inherited ignore flag from the Bash session). Check a foreground Git Bash session and a plain Windows Terminal session before release.
- **Console window watcher checked on Windows Terminal only.** Here the default console host is Windows Terminal, which shows each console as a tab (the watcher reads the tab title). A machine with the classic console host (`ConsoleWindowClass` windows) has not been run.
- **Watcher run without a bundled copy not done.** The release GUI was checked with the bundled ffmpeg (`ffmpeg/` beside the exe). The PATH-only path uses the same `tool_command`, but it has no watcher run.
- **Encoder test encodes are not cancel-aware.** `FfmpegTools::encoder_usable` runs a 0.2 s test encode for hardware encoders and reaps it with `status()`. It is not stopped by the cancel token. Acceptable while it stays that short.
- **Bundled lookup on macOS and Linux is unit-tested only** (candidate folders). Not run on either platform; the phase 3 packages will exercise it.
- **Killing the CLI or GUI from outside still orphans ffmpeg** (existing item, unchanged in this phase).
- **Baseline build location.** The baseline binaries and the resume work folder were put in `C:/Users/Caspe/Projects/idvd-build-baseline/baseline-0.1.0/` instead of `target/baseline-0.1.0/`, because a Bash hook blocks commands that mention `target`. Move them if the user prefers (the work folder is needed by phase 6).
