---
title: "InterDVD: Interactive DVD-to-MKV Suite"
description: "Rust workspace: dvd-packer (DVD-Video to single interactive MKV) and dvd-player (libmpv player with DVD VM and menu overlays)"
status: in-progress
priority: P1
effort: "~15w"
tags: [rust, dvd, matroska, ffmpeg, libmpv, egui]
blockedBy: []
blocks: []
created: 2026-12-06
---

# InterDVD: Interactive DVD-to-MKV Suite

## Overview

Public project name: **InterDVD** (chosen by the user 2026-12-06; crate names stay `dvd-*`).

Build two tools from the accepted v1.1 design
([design doc](../reports/brainstorm-261206-2141-interactive-dvd-to-mkv-suite-design-v1-1.md)):
`dvd-packer` converts a decrypted `VIDEO_TS` folder or ISO into one `.mkv` carrying
video, all audio/subtitle streams and full navigation data; `dvd-player` plays it with
working menus, and plays ordinary files as a plain player.

Greenfield repo: no code, no git, no README yet. Order is risk-first: spikes, parser,
VM with oracle, extraction, mux, player core, then the two GUIs.

## Contract

- **Constraints:** Rust; Windows/macOS/Linux; single output file; own code Apache-2.0 (changed from dual MIT/Apache by the user 2026-12-06)
  with no GPL crate linked; ffmpeg user-installed and run as a subprocess; libmpv LGPL build,
  dynamically linked; native resolution by default, upscale optional.
- **Non-goals:** decryption; DVD-Audio/DVD-ROM extras/closed captions; truly seamless
  mid-cell angle switch; main-feature-first fallback ordering; UDF-only images.

## Goals

| # | Goal | Priority |
|---|------|----------|
| 1 | Navigation trace parity with libdvdnav on corpus discs | P1 |
| 2 | Single MKV plays interactively in `dvd-player`, plainly in VLC/mpv | P1 |
| 3 | Multi-angle selection and switching work | P1 |
| 4 | No GPL crate in either binary | P1 |
| 5 | HandBrake-style packer GUI, IINA-style player UI | P2 |

## Phases

| # | Phase | Status |
|---|-------|--------|
| 1 | [Workspace Setup and Risk Spikes](./phase-01-start.md) | Completed |
| 2 | [Source Reader and IFO Parser](./phase-02-source-reader-and-ifo-parser.md) | Completed |
| 3 | [VM Decoder, Interpreter and Trace Oracle](./phase-03-vm-decoder-interpreter-and-trace-oracle.md) | Completed |
| 4 | [VOB Walker, Angles and Subpicture Rendering](./phase-04-vob-walker-angles-and-subpicture-rendering.md) | Done, angles unverified (no multi-angle disc) |
| 5 | [Encode, Measure, Manifest and Mux](./phase-05-encode-measure-manifest-and-mux.md) | Completed |
| 6 | [Player Core](./phase-06-player-core.md) | Done on Windows; macOS playback checked on Apple Silicon (traces, cell ends); angles, nav timer, Finder and window chrome unverified |
| 7 | [Packer GUI](./phase-07-packer-gui.md) | Completed |
| 8 | [Player Polish and Packaging](./phase-08-player-polish-and-packaging.md) | Done on Windows; macOS arm64 `.dmg` made and run; Intel, universal, Linux and clean-machine install unverified |

## Dependencies

```text
1 -> 2 -> 3 --------.
     2 -> 4 -> 5 ---+-> 6 -> 8
               5 -> 7
```

- Phase 1 spike results can change phases 5 and 6 (mux strategy, stop mechanism, subtitle path).
- Phases 3 and 4 both need only phase 2 and can overlap.
- Phase 7 needs only phase 5; it can run alongside phase 6.
- External: ffmpeg on PATH (found locally: 2024-10 gyan.dev full build), a libmpv LGPL build,
  libdvdnav for the dev-only oracle, a test corpus supplied via `IDVD_CORPUS` (never committed).

## Design refinements made while planning

- **Angles:** each angle of a multi-angle block is its own cell (own VOB/Cell ID) inside a PGC
  angle block. The manifest therefore models angle blocks as cells with `block_mode` /
  `block_type`, and extraction routes interleaved units by the VOB/Cell ID in each NAV pack.
  The `angles: [...]` array in design section 6 is dropped.
- **Checked:** libmpv render API offers only `opengl` and `sw` types. The local ffmpeg `dvdsub`
  decoder has `-palette` / `-ifo_palette`, but these act on decode, not stream copy, so the
  subtitle palette path is still a phase 1 spike.

- **libmpv FFI crate (user decision 2026-12-06):** the libmpv FFI boundary lives in its own
  crate `crates/dvd-mpv-sys`, the only crate allowed to use `unsafe`; `dvd-player` depends on
  it and keeps `unsafe_code = "deny"`. Applies to phase 6.

## Success Criteria

- [x] Trace parity: scripted input sequences give the same PGC/cell/button trace as libdvdnav on every corpus disc (24 runs, 0 differences on the one corpus disc; live player traces identical)
- [ ] Every corpus menu button highlights and lands on the same target as a reference player (targets equal libdvdnav for all buttons; highlight pixels compared with VLC on one menu only, the rest by eye)
- [x] No frame from a neighbouring timeline range is visible at any cell end or still (49 cell-end captures match the last frame; only 10 are distinguishable from the next range)
- [ ] Angle selection plays the right angle; mid-cell switch lands at the same offset (synthetic tests only; no multi-angle disc)
- [ ] Output plays start to end in VLC and mpv with correct A/V sync (mpv fast decode to the end and 0 ms join offsets measured; VLC start and end only; no real-time full playback)
- [x] `cargo deny check licenses` passes for both binaries

## Open questions

1. A multi-angle disc and a multi-VTS disc (differing audio sets) must be sourced; the current corpus has neither. Needed before phase 4 and phase 5 can close as verified.

## Validation Log

### Session 1 — 2026-12-06
**Trigger:** post-plan handoff, user chose validate.
**Questions asked:** 4

#### Questions & Answers

1. **[Assumptions]** Which kinds of disc do your VIDEO_TS test folders include?
   - Options: Multi-angle | Animated menus | Multi-VTS | Not sure / none
   - **Answer:** Animated menus
   - **Rationale:** acceptance criteria for angles and per-domain stream maps have no real disc behind them yet.
2. **[Architecture]** Where should the libdvdnav trace oracle be built?
   - Options: WSL/Linux (Recommended) | MSYS2 on Windows | No oracle
   - **Answer:** MSYS2 on Windows
   - **Rationale:** sets the phase 3 toolchain; WSL becomes the fallback.
3. **[Scope]** Which platforms can you test packaged builds on?
   - Options: Windows | macOS | Linux
   - **Answer:** Windows, macOS
   - **Rationale:** Linux packages are built but ship labelled unverified.
4. **[Tradeoffs]** Fallback if one ffmpeg command cannot mux the per-domain tracks?
   - Options: Rust muxer (Recommended) | mkvmerge
   - **Answer:** Rust muxer
   - **Rationale:** confirms the fallback already written into phases 1 and 5.

#### Confirmed Decisions
- Oracle on MSYS2 (mingw libdvdnav packages); WSL/Linux only if that fails.
- Verified platforms: Windows and macOS. Linux: build and package, no verification claim.
- Mux fallback: pure-Rust Matroska muxer.
- Corpus gap: multi-angle and multi-VTS discs to be sourced by the user.

#### Impact on Phases
- Phase 3: oracle toolchain and risk updated.
- Phase 4: missing multi-angle disc is now a known gap, not a risk.
- Phase 5: multi-VTS verification gap added.
- Phase 6: macOS GL check stays at step 1; Linux not in the acceptance pass.
- Phase 8: Linux package unverified; acceptance on Windows and macOS.

### Verification Results
- Tier: Full by phase count, but the repo has no code, so file/symbol claims describe files to create.
- Environment claims checked: 5. Verified: 5 | Failed: 0 | Unverified: 0
  (ffmpeg on PATH; `dvdsub` decoder palette options present; no `dvdvideo` demuxer in the local build, unused by the plan; mpv not installed; no git repo, so the worktree plan pointer could not be set.)
- Still unverified by design, owned by phase 1 spikes A to F.

### Whole-Plan Consistency Sweep
- Searched all plan files for: oracle platform, corpus assumptions, Linux verification, mux fallback, `angles` array. No contradictions left.
- Known stale item outside the plan: design doc section 6 still shows the `angles: [...]` array; `plan.md` "Design refinements" supersedes it and phase 1 step 3 carries the corrected design into `docs/system-architecture.md`.

<!-- slug: interactive-dvd-to-mkv-suite -->
