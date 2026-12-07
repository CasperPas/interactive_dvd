# Phase 2: macOS app behaviour

**Goal:** the programs behave as Mac apps when started from Finder, not just a terminal.

## Known defects (found by reading the code)
1. **ffmpeg not found from Finder.** `crates/dvd-transcode/src/ffmpeg_locator.rs::find_on_path` searches
   `PATH` only; Finder gives apps `/usr/bin:/bin:/usr/sbin:/sbin`. After `PATH`, on macOS also try
   `/opt/homebrew/bin`, `/usr/local/bin`, `/opt/local/bin`. Keep `PATH` first, and keep ffmpeg and
   ffprobe from the same folder. Make the folder list a parameter of an inner function and unit-test it.
   Say `brew install ffmpeg` in the macOS not-found text.
2. **`--help` opens a message box.** `crates/dvd-player/src/main.rs` shows dialogs in every release build
   because Windows has no console. For usage/help text make that Windows-only. Keep the start-up error
   dialog on all platforms (Finder has no console either).
3. **libmpv not-found text** names `tools/fetch-libmpv.ps1`; on macOS/Linux name
   `tools/make-lgpl-libmpv.sh`. `libmpv_locator.rs` should also find that script's output in
   `third_party/libmpv/lib/` in development.
4. **Window chrome** (`ui/window_chrome.rs`, `MacTransparent`): check that traffic lights show and do not
   cover the title, title-bar drag and double click work, and fullscreen enters and leaves cleanly.

## Added features (both in scope, user decision 2026-12-07)
- A. **VideoToolbox HEVC:** add `HevcVideotoolbox` to `VideoCodec` in `encode_settings.rs`
  (`hevc_videotoolbox`, `hevc-videotoolbox`), `_videotoolbox` in `is_hardware_encoder`, its quality
  arguments (`-q:v`, 1..100, HIGHER is better, unlike CRF) wherever `video_codec_args` is built, the GUI
  list and CLI help. Forced keyframes at cell starts must still hold: prove with a real pack.
- B. **Open from Finder:** `CFBundleDocumentTypes` for `.mkv` (role Viewer, rank Alternate) and handling
  of the macOS open-file Apple event. First check whether the eframe/winit version in use delivers it.
  If it needs `unsafe` Objective-C, put it in `dvd-mpv-sys` or report before adding a crate.

## Done when
Each item has a unit test where it is pure logic. `env -i HOME=$HOME PATH=/usr/bin:/bin:/usr/sbin:/sbin`
runs of the packer find Homebrew's ffmpeg. Tests, clippy and fmt clean.
