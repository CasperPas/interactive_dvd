---
title: "Phase 8: Player Polish and Packaging"
status: in-progress
priority: P2
effort: "2w"
dependencies: [6, 7]
---

# Phase 8: Player Polish and Packaging

## Overview

Give `dvd-player` its IINA-style interface and ship both tools as download-and-run packages
for Windows, macOS and Linux.

## Context Links

- Draft v1.0 sections 6.1 (UX) and 7 (packaging), design v1.1 sections 3 (licensing) and 7

## Requirements

- [ ] Chromeless dark window: custom titlebar area, native traffic lights on macOS, custom caption buttons on Windows/Linux, window drag and resize
- [x] Floating translucent pill controller: play/pause, seek bar with chapter marks, time, volume, fullscreen; fades after 2.5 s of pointer inactivity
- [x] DVD controls in the pill when an interactive file is open: Root Menu, Title Menu, Prev/Next Chapter, Audio, Subtitles, Angle
- [x] Blurred-video backdrop behind the pill (shader pass over the rendered frame)
- [x] Scroll/trackpad: volume and scrubbing; scrubbing locked while a menu is active
- [x] Plain-file mode complete: track menus, chapters, subtitles, drag-and-drop, remembered volume
- [ ] Packages: Windows `.zip` and `.msi`, macOS universal `.dmg`, Linux `.AppImage`; each bundles an LGPL libmpv as a replaceable shared library and does not bundle ffmpeg
- [x] Licence notices: own licences, third-party crate notices, libmpv LGPL text and source pointer
- [x] User docs: install, ffmpeg requirement, packing, playing, known limits

## Architecture

```text
crates/dvd-player/src/ui/
  theme.rs                  colours, spacing, type scale (single source for both GUIs' look)
  window_chrome.rs          titlebar region, caption buttons, drag/resize hit areas
  osc_pill.rs               layout, fade state machine, DVD control group
  seek_bar.rs               chapter marks, hover time, cell-range limits from seek_guard
  track_menus.rs            audio / subtitle / angle popups (DVD streams or plain tracks)
  backdrop_blur.rs          downsample + blur of the frame region under the pill
  gestures.rs               scroll and trackpad mapping

packaging/
  windows/   macos/   linux/     per-OS scripts and manifests
  third-party-notices           generated from cargo metadata
.github/workflows/release.yml   build matrix, cargo deny, artefacts (if the repo is hosted on GitHub)
docs/
  design-guidelines.md  deployment-guide.md  user-guide.md
```

## Related Code Files

- Create: files listed above
- Delete: `crates/dvd-player/src/ui/minimal_hud.rs` once the pill replaces it
- Modify: `README.md`, `docs/system-architecture.md` (final state), `docs/project-roadmap.md` if kept

## Implementation Steps

1. `theme.rs` and `docs/design-guidelines.md`; restyle the packer GUI from the same theme.
2. `window_chrome.rs` per OS.
3. `osc_pill.rs`, `seek_bar.rs`, fade behaviour; then DVD control group wired to the phase 6 runtime events.
4. `track_menus.rs`, `gestures.rs`, plain-file features.
5. `backdrop_blur.rs`; measure frame time, provide a flat translucent fallback when the blur is too slow.
6. Produce or pin the LGPL libmpv build per OS (from phase 1 spike E: Windows = `mpv-dev-lgpl-x86_64` from zhongfly/mpv-winbuild; macOS source still open); verify the shipped library's build flags.
7. Packaging scripts per OS; run the Windows and macOS packages on a clean machine or VM.
8. Third-party notices; `cargo deny` in the release pipeline.
9. Final acceptance: all six plan success criteria on packaged builds; write user docs.

## Todo

- [x] Theme and design guidelines
- [ ] Window chrome on three OSes
- [x] OSC pill, seek bar, DVD controls
- [x] Track menus, gestures, plain-file mode
- [x] Backdrop blur with fallback
- [ ] LGPL libmpv per OS
- [ ] Packages and release pipeline
- [x] Notices and user docs
- [ ] Final acceptance on packaged builds

## Progress Notes

- Theme lives in its own crate `crates/dvd-ui-theme` (shared by both windows) instead of
  `dvd-player/src/ui/theme.rs`; the GL blur pass lives in `dvd-mpv-sys` (the only `unsafe` crate), the
  player's `ui/backdrop_blur.rs` drives it.
- Windows `.zip` and `.msi` made and run from an unpacked copy (player on a packed file, packer window,
  CLI inspect/pack/trace). The macOS Apple Silicon `.dmg` was made and run on an M5 Pro (macOS 27.0.1);
  the Linux `.AppImage` script and `.github/workflows/release.yml` are written and statically checked only
  (shellcheck, actionlint).
- Open: window chrome by hand on each OS, Linux package run, Intel and universal macOS builds,
  clean-machine/VM run, multi-angle disc, a person's eye pass. See backlog "Player polish and packaging".

## Success Criteria

- Packaged apps install and run on clean Windows and macOS systems; the Linux `.AppImage` builds and is published labelled unverified. The packer finds a user-installed ffmpeg or explains how to get one.
- All six success criteria in `plan.md` pass on packaged builds.
- Shipped libmpv is an LGPL build and can be swapped by replacing the shared library.
- UI holds display refresh rate during playback with the pill visible.

## Risk Assessment

- **Borderless-window behaviour differs per OS** (snap, resize borders, Wayland decorations). Signal: broken drag/resize on one OS. Response: fall back to native decorations on that OS rather than ship a broken window.
- **macOS universal build of libmpv and notarisation.** Signal: more than three days spent. Response: ship Apple Silicon only first and tell the user; unsigned build documented as such.
- **Blur cost on integrated GPUs.** Response: automatic flat fallback from step 5.
- **Linux cannot be tested** (user has Windows and macOS only). Response: build and package it, run only automated checks, label it unverified in the release notes and user guide.
<!-- Updated: Validation Session 1 - verified platforms are Windows and macOS -->

## Security Considerations

Packages bundle only our binaries and libmpv; no auto-update or network access in v1.

## Next Steps

Packages, window titles and docs use the public name InterDVD.
