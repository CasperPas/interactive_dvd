---
phase: 6
title: "Acceptance and docs"
status: pending
priority: P1
effort: "1d"
dependencies: [3, 5]
---

# Phase 6: Acceptance and docs

## Overview
Prove the plan's acceptance criteria on the built packages and bring the docs in line.

## Implementation Steps
1. `cargo test`, clippy, fmt, `cargo deny check licenses`; corpus tests with `IDVD_CORPUS` at the NEF discs.
2. Windows package, reduced `PATH`: pack NEF Beginner with HEVC NVENC and SVT-AV1; live traces equal CLI traces;
   40 menu jumps with no `Could not find ref with POC`.
3. GUI pack with the console-window watcher; Cancel then Resume; close during a pack then resume.
4. Resume a work folder made by the current 0.1.0 build: nothing re-encoded.
5. Mac and Linux checks of phase 3; Windows VM without ffmpeg.
6. Docs.

## Related Docs
- `README.md`: requirements, options, status
- `docs/system-architecture.md`: "never bundled" (lines 19, 46, 344), encoder table
- `docs/deployment-guide.md`: FFmpeg build, guards, sources archive, release steps
- `docs/user-guide.md`: ffmpeg section, presets, Advanced, using your own ffmpeg
- `docs/design-guidelines.md`: Advanced section; `packaging/windows/README.txt`
- `plans/261206-1444-interactive-dvd-to-mkv-suite/backlog.md`: unverified encoders, remaining items

## Success Criteria
- [ ] Every acceptance criterion in `plan.md` ticked with evidence, or listed as not verified
- [ ] No doc still says ffmpeg must be installed or is never bundled (grep)

## Risk Assessment
Intel and AMD encoders and the Windows VM may be out of reach: ship them labelled unverified, do not claim them.
