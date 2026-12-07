---
title: "InterDVD runs on macOS"
date: 2026-12-07
summary: "Player, packer and an Apple Silicon .dmg work on macOS 27; window checks by a person are open"
---

# InterDVD runs on macOS

## What happened
- Plan `plans/261207-1016-macos-support`, branch `feat/macos-support`: LGPL libmpv build, player and packer fixes,
  VideoToolbox HEVC, Open from Finder, arm64 `.dmg`. Gates: 236 tests, clippy, fmt, licences.

## Findings
- Menus showed the wrong picture: mpv rebases time to a file's first stored packet, here audio at 3.667 s.
  Fixed with `rebase-start-time=no` for interactive files; a file-format change was proposed first and was wrong.
- `-max_interleave_delta 0` also fixed the packet order, but buffers the rest of the file when a subtitle track ends
  early (666 MB on a 576 MB test); removed.
- `LSMinimumSystemVersion` from the highest library `minos` (27.2) kept the player from opening on macOS 27.0.1.
  Running the binary directly hides this; test packages through `open`.
- `eframe::create_native` swallows start-up errors; the player keeps them itself.
- Menu cells hold one frame: pick frames by pts, not `ffmpeg -ss`, when comparing.
- Window checks fail silently on a locked screen (fullscreen never changes size).

## Still open
- A person: fullscreen, traffic lights, drag/resize, Finder double click, sound.
- Release workflow: scripts lack the executable bit. Intel and universal untested.
- One unexplained launch panic in a pre-commit build.

> Historical work record, not durable authority.
