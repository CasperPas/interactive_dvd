# Phase 1: LGPL libmpv and first run

**Goal:** the main technical risk is settled: mpv renders into eframe's OpenGL context on macOS.

## Read first
`tools/make-lgpl-libmpv.sh`, `crates/dvd-player/src/{main,gl_context,app_view,cli_options}.rs`,
`crates/dvd-player/src/mpv/{libmpv_locator,mpv_player}.rs`, `crates/dvd-player/src/script/script_step.rs`
(script steps), `crates/dvd-mpv-sys/src/{mpv_renderer,backdrop_blur,gl_framebuffer}.rs`, README "Pack".

## Steps
1. `brew install meson ninja nasm`. jinja2: use a venv outside the repo and put it first on `PATH`;
   never `--break-system-packages` on this Mac.
2. Run `tools/make-lgpl-libmpv.sh <repo>/third_party/libmpv` with `IDVD_LIBMPV_WORK` outside the
   repo. (`third_party/libmpv/` is git-ignored.) Fix the script where it fails; keep every pin
   (change a pin only if that version cannot build on macOS, and report why).
   Audio output must include coreaudio; the render API must include OpenGL.
3. Pack the test disc: `cargo run --release -p dvd-packer-cli -- pack /Users/jeffle/Downloads/BeginnerDVD/VIDEO_TS ...`
   (options: README / `pack --help`). Output and work folder outside the repo (about 66 GB free).
4. Run the player with `IDVD_LIBMPV=<prefix>/lib/libmpv.2.dylib`, `--mute`, `--script`, `--capture-dir`,
   `--trace`, `--exit-after-script`. Script: start, wait for a menu, capture, select and click each
   button, capture, play a title, pause, show the pill (`pointer`), capture, next chapter.
5. Read the captured PNGs. Fix what is broken at its cause: black or flipped video, half or quarter size
   on Retina, misplaced highlights or hit test, blur errors, GL errors in the log, crash on exit
   (the render context must be freed while GL is current).

## Done when
The player shows the menu, highlights and title video in captures; the log has no GL or mpv error; it
exits with code 0; `cargo test --workspace` and `cargo clippy --workspace --all-targets` are clean.
Report the `.mkv` path, the libmpv prefix and the capture paths.

## Risk
If mpv cannot render in eframe's context at all, stop and report with the log; do not redesign.
