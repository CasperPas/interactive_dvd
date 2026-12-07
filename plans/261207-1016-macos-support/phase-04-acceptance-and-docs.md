# Phase 4: Acceptance and docs

**Goal:** evidence for every acceptance criterion in `plan.md`, on the packaged apps.

## Steps
1. Player traces: run the six generic scenarios in `crates/dvd-core/tests/scenarios/` live
   (`--script ... --trace`), and the same with `dvd-packer-cli trace`; diff the normalised traces.
2. Cell ends: `--capture-cell-ends`; no frame of a neighbouring range.
3. Plain mode: an ordinary video with subtitles.
4. Packer app: open the disc and pack through `--script`; cancel and resume; ffmpeg found from Finder's `PATH`.
5. Regression: `inspect` and `pack` on `/Users/jeffle/Downloads/VIDEO_TS`.
6. Docs: README status, `docs/user-guide.md`, `docs/deployment-guide.md`, the release notes text in
   `release.yml`, and the main plan's phase 6/8 and backlog entries. Claim only what was run; Intel stays unverified.

## Needs a person
Mouse drag and resize of the window, Finder double click, sound by ear.

## Results (2026-12-07, Apple Silicon, macOS 27.0.1)

| Step | Result |
|------|--------|
| 1. Live vs CLI traces | Equal in 13/13 runs (Beginner disc) and 14/14 runs (disc 2) |
| 2. Cell ends | 27/27 captures match the last frame of their cell (Beginner disc); 3 are distinguishable from the next range, most title cells end on black |
| 3. Plain mode | Plain file plus dropped `.srt` checked |
| 4. Packer app | Pack, cancel and resume checked; ffmpeg from Finder's PATH not checked |
| 5. Regression | Not recorded in this round |
| 6. Docs | Updated in the main plan (phases 6 and 8, backlog), the README status, `docs/`, and the release notes text in `release.yml` |

Also: VideoToolbox HEVC packs both discs with every cell start on a keyframe; tests, clippy, fmt and
`cargo deny check licenses` pass; both apps start through LaunchServices from the mounted arm64 `.dmg`
and load only bundled or system libraries.

Needs a person: fullscreen, traffic lights, window drag and resize, Finder double click, sound by ear.
Untested: Intel, universal, release workflow. See `plan.md` for the release pipeline findings (script
executable bits, publish job).
