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
