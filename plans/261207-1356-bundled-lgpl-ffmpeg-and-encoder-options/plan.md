---
title: "Bundled LGPL FFmpeg and encoder options"
description: "Ship an LGPL FFmpeg with the packer, hide its console windows, detect the machine's encoders and add advanced encoder options"
status: in-progress
priority: P1
effort: "~8d"
tags: [ffmpeg, packaging, licence, packer-gui, encoders]
blockedBy: []
blocks: []
created: 2026-12-07
---

# Bundled LGPL FFmpeg and encoder options

## Contract

- **Outcome:** install InterDVD and pack at once: no ffmpeg to install, no console windows flashing.
  The Video tab lists every encoder that works on this machine and has an Advanced section.
- **Constraints:**
  - InterDVD stays Apache-2.0. FFmpeg runs as a separate program (`ffmpeg`, `ffprobe` + shared libraries),
    built without `--enable-gpl`, `--enable-nonfree` or `--enable-version3` (LGPL 2.1+).
  - `unsafe_code = "deny"` stays; only `dvd-mpv-sys` uses unsafe.
  - The `.mkv` format, work folders and saved settings stay compatible; default settings must give the same
    encode fingerprint as today, so unfinished packs still resume.
  - Every cell start stays an exact keyframe: no option may break that.
- **Non-goals:** linking `libav*` into InterDVD; a GPL edition; Android/iOS apps; packing on phones; video
  filters beyond today's (denoise, sharpen); two-pass encoding; changing the player's libmpv.

## User decisions (2026-12-07)

1. Bundle an LGPL FFmpeg as a program, not a linked library. Replaces "ffmpeg is never bundled" in the
   [main plan](../261206-1444-interactive-dvd-to-mkv-suite/plan.md) and the
   [macOS plan](../261207-1016-macos-support/plan.md); both stay as history.
2. No GPL edition. People who want x265/x264 choose their own ffmpeg; the picker stays.
3. Detect encoders per machine; add an Advanced section.
4. The bundled FFmpeg is version 9.1.

## Design choices made in this plan

| Choice | Why |
|---|---|
| Lookup order: user's choice, bundled, then `PATH` | Same behaviour on every machine; own ffmpeg still wins |
| FFmpeg 9.1 (newest 9.1.x patch, SHA-256 fixed in phase 2) | User decision 2026-12-07 |
| Own FFmpeg build, separate from libmpv's | Configuration and source are known; cannot regress playback |
| `Balanced Upscale` becomes SVT-AV1 10-bit CRF 24 | x265 is not in the bundle |
| Options are a checked list, not free command-line text | A free text field could break keyframes or write other files |

## Phases

| # | Phase | Status | Effort | Depends on |
|---|-------|--------|--------|---|
| 1 | [Hidden processes and bundled lookup](./phase-01-hidden-ffmpeg-processes-and-bundled-lookup.md) | Done | 0.5d | - |
| 2 | [LGPL FFmpeg build](./phase-02-lgpl-ffmpeg-build.md) | Done | 2d | - |
| 3 | [Packages and licences](./phase-03-packages-and-licences.md) | Windows and macOS arm64 done; Linux in containers only | 1.5d | 1, 2 |
| 4 | [Encoder detection](./phase-04-encoder-detection.md) | Done | 1.5d | 1 |
| 5 | [Advanced encoder options](./phase-05-advanced-encoder-options.md) | Done | 1.5d | 4 |
| 6 | [Acceptance and docs](./phase-06-acceptance-and-docs.md) | Windows and macOS arm64 done; rest unverified | 1d | 3, 5 |

Order: 1 first (removes the flashing at once). Then 2-3 and 4-5 can go side by side.

## Acceptance criteria

- [ ] Windows without ffmpeg on `PATH`: install the `.msi`, pack a disc, play the result
- [x] No console window appears during a whole GUI pack
- [ ] `ffmpeg -buildconf` of every package has no gpl, nonfree or version3; the matching source archive is made
- [x] The encoder list equals what really encodes on the machine, and says why others are missing
- [x] Advanced options reach ffmpeg, are saved, and a bad value is refused before the pack starts
- [x] Cancel, Resume and CLI Ctrl-C work and leave no ffmpeg running
- [x] A work folder from the current version resumes without re-encoding
- [x] macOS and Linux packages built and checked, or listed as not verified

## Needs a person or other machine

macOS Intel and universal builds; Intel and AMD encoders (this PC has only an RTX 3060: HEVC and H.264 NVENC
work, AV1 NVENC does not); a clean Windows VM.

<!-- slug: bundled-lgpl-ffmpeg-and-encoder-options -->
