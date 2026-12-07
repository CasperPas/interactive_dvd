---
title: "InterDVD on macOS"
description: "Make the packer, player and .dmg work on macOS, checked on a real Apple Silicon Mac"
status: pending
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
| 4 | [Acceptance and docs](./phase-04-acceptance-and-docs.md) | Pending |

Sequential. Each phase is run by `phase-implementer` and checked by the controller before the next.

## Test discs (read only, never commit or modify)

- `/Users/jeffle/Downloads/BeginnerDVD/VIDEO_TS` (1.9 GB, 16 titles): the main test disc.
- `/Users/jeffle/Downloads/VIDEO_TS` (4.1 GB, the disc used on Windows): regression check.

## Acceptance criteria

- [ ] `tools/make-lgpl-libmpv.sh` builds; the dylib is `-Dgpl=false` and its FFmpeg has no GPL parts
- [ ] The test disc packs to one `.mkv` with no verification error
- [ ] The player shows video (not black, right way up, right size on Retina); menus, highlights, clicks,
      chapters and audio work; live traces equal the CLI traces (live traces: 13 of 13 runs equal the CLI traces; evidence `p4/traces/cli`, `p4/traces/live`, `p4/scripts/compare-traces.py`; the other parts still need a person or a rerun)
- [ ] The pill blur, fullscreen, traffic lights, window drag and resize work
- [ ] The packer app started from Finder (PATH without Homebrew) finds ffmpeg
- [x] Both apps run from the mounted `.dmg` and load no library from `/opt/homebrew` or the build tree (static check of every Mach-O in the mounted image: no `/opt/homebrew`, `/Users` or rpath outside the bundle)
- [ ] A disc packs with VideoToolbox HEVC, cells starting on keyframes; an `.mkv` opens in the player from Finder
- [x] 224+ tests pass; clippy and fmt clean; `cargo deny check licenses` ok (235 tests passed, 0 failed; clippy 0 warnings; fmt and deny ok)
