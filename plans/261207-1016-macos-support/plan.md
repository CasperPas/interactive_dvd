---
title: "InterDVD on macOS"
description: "Make the packer, player and .dmg work on macOS, checked on a real Apple Silicon Mac"
status: in-progress
priority: P1
created: 2026-12-07
---

# InterDVD on macOS

Continues the open macOS items of [the main plan](../261206-1444-interactive-dvd-to-mkv-suite/plan.md)
(phases 6 and 8).

## Contract

- **Outcome:** `dvd-packer-cli`, `InterDVD Packer.app` and `InterDVD Player.app` work on this Mac
  (Apple M5 Pro, macOS 27), from source and from a `.dmg`.
- **Constraints:** LGPL libmpv only (`-Dgpl=false`), replaceable dylib; ffmpeg not bundled; no GPL crate;
  `unsafe` only in `dvd-mpv-sys`; Windows/Linux behaviour and the file format unchanged.
- **User decisions (2026-12-07):** all phases without stopping; VideoToolbox HEVC and Open from Finder are in; `.dmg` is Apple Silicon only.
- **Non-goals:** notarisation, Intel verification (no Intel Mac here), Linux, multi-angle discs.

## Phases

| # | Phase | Status |
|---|-------|--------|
| 1 | [LGPL libmpv and first run](./phase-01-libmpv-and-first-run.md) | Completed |
| 2 | [macOS app behaviour](./phase-02-macos-app-behaviour.md) | Done; window chrome needs a person |
| 3 | [Package (.dmg)](./phase-03-dmg-package.md) | Completed |
| 4 | [Acceptance and docs](./phase-04-acceptance-and-docs.md) | Done; window checks need a person |

Sequential. Each phase is run by `phase-implementer` and checked by the controller before the next.

## Test discs (read only, never commit or modify)

- `/Users/jeffle/Downloads/BeginnerDVD/VIDEO_TS` (1.9 GB, 16 titles): the main test disc.
- `/Users/jeffle/Downloads/VIDEO_TS` (4.1 GB, the disc used on Windows): regression check.

## Acceptance criteria

- [x] `tools/make-lgpl-libmpv.sh` builds; the dylib is `-Dgpl=false` and its FFmpeg has no GPL parts
- [x] The test disc packs to one `.mkv` with no verification error (both discs packed with VideoToolbox HEVC; every cell start on a keyframe)
- [ ] The player shows video (not black, right way up, right size on Retina); menus, highlights, clicks,
      chapters and audio work; live traces equal the CLI traces. Evidence so far: live traces equal CLI
      traces in 13/13 runs (Beginner disc) and 14/14 runs (disc 2); 27/27 cell-end captures match the last
      frame of their cell on the Beginner disc (3 are clearly distinguishable from the next range; most
      title cells end on black); DVD subtitles seen on disc 2. Captures at Retina size (1920x1200 for a
      960x600 window) show upright, full-size video. Open: sound by ear (every run was muted) and real mouse clicks.
- [ ] The pill blur, fullscreen, traffic lights, window drag and resize work (fullscreen and window chrome need a person)
- [x] The packer app started from Finder (PATH without Homebrew) finds ffmpeg (run from the mounted image with `PATH=/usr/bin:/bin`, and through `open`)
- [x] Both apps run from the mounted `.dmg` and load no library from `/opt/homebrew` or the build tree (static check of every Mach-O in the mounted image: no `/opt/homebrew`, `/Users` or rpath outside the bundle; both apps started through LaunchServices from the mounted arm64 `.dmg` and loaded only bundled or system libraries)
- [ ] A disc packs with VideoToolbox HEVC, cells starting on keyframes (done for both discs); an `.mkv` opens in the player from Finder (needs a person: Finder double click)
- [x] 224+ tests pass; clippy and fmt clean; `cargo deny check licenses` ok (236 tests passed, 0 failed; clippy 0 warnings; fmt and deny ok)

## Evidence and limits (2026-12-07)

- Apple Silicon only, macOS 27.0.1. Intel and universal builds are untested; the release workflow has not run.
- Plain file plus a dropped `.srt`: checked. Packer app: pack, cancel and resume checked.
- Live playback checks are scripted captures and trace diffs, read by eye in the session; no person has
  sat at the window yet.
- Known, not reproduced: one launch panic at 11:37 in a pre-commit development build; not seen in 30
  later launches. Recorded in the main plan's backlog.
- Known behaviour: the on-screen controls cover subtitles while they are shown (existing behaviour, not macOS-specific).
- Known, plain mpv only: a packed file whose first stored packet is late audio can skip the opening menu
  images in plain mpv. The InterDVD player is unaffected (`rebase-start-time=no`).

## Release pipeline findings (not fixed here)

- `packaging/macos/make-macos-dmg.sh`, `packaging/linux/make-linux-appimage.sh` and `tools/make-lgpl-libmpv.sh`
  are committed without the executable bit (git mode 100644). `release.yml` runs them directly, so the
  macOS slice, Linux and libmpv jobs fail with "permission denied" until the bit is set. File modes were
  not changed in this round.
- The `publish` job downloads every artifact with `merge-multiple: true` and no pattern, so it may pick
  up the `macos-slice-*` folders as well as the `.dmg` files. Unverified; the `gh release create` glob
  `dist/*` would then include directories.
