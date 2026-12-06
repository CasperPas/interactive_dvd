---
title: "Phase 7: Packer GUI"
status: completed
priority: P2
effort: "1w"
dependencies: [5]
---

# Phase 7: Packer GUI

## Overview

`dvd-packer-gui`: a single-window `eframe`/`egui` front end over the same `PackJob` the CLI
uses. No conversion logic lives in the GUI.

## Context Links

- Draft v1.0 section 5.3 (HandBrake-inspired layout), design v1.1 section 8 (GUI additions)

## Requirements

- [x] Top bar: open `VIDEO_TS` folder or ISO (native dialog via `rfd`, drag-and-drop), disc summary badge (titles, menus, runtime, standard/resolution/frame rate), output path
- [x] ffmpeg status row: detected path and version, or an error with a path picker
- [x] Tabs: Summary/Presets, Video (codec, quality 18 to 32, preset, deinterlace, optional upscale), Audio and Subtitles (per-track include, copy or re-encode), Structure (tree of menus/titles/PGCs/angles, skip and first-play retarget)
- [x] Footer: four-stage progress (Parsing, Extracting overlays, Encoding, Packing) with ETA and live fps; cancel; resume of an interrupted job
- [x] Codec list limited to encoders the detected ffmpeg actually has
- [x] UI never blocks: parsing and packing run on worker threads, state arrives over channels

## Architecture

```text
crates/dvd-packer-gui/src/
  main.rs
  app_state.rs             source, parsed Disc summary, settings, job status
  worker.rs                threads for inspect and PackJob; progress channel -> repaint
  panels/
    source_bar.rs  ffmpeg_status.rs  summary_tab.rs  video_tab.rs
    audio_subtitle_tab.rs  structure_tab.rs  progress_footer.rs
  settings_store.rs        last-used settings and ffmpeg path (per-user config dir)
```

`PackJob` settings and progress event types come from `dvd-transcode`; the Structure tab's
tree comes from the same data as `inspect --json`.

## Related Code Files

- Create: files listed above
- Modify: `dvd-transcode` only to expose anything the CLI used privately (settings structs, preset list, encoder probe)
- Modify: `README.md` (GUI usage, screenshots optional)

## Implementation Steps

1. App shell, source bar, background parse, summary badge.
2. ffmpeg status and encoder probe; preset list.
3. Video and Audio/Subtitle tabs bound to the `PackJob` settings structs.
4. Structure tab with skip and first-play options; show the manifest validation result before starting.
5. Worker, progress footer, cancel, resume.
6. Settings persistence; error surfaces (missing ffmpeg, unreadable source, validation failure) in plain language.
7. Pack one corpus disc end to end from the GUI and compare the output with the CLI's for the same settings.

## Todo

- [x] Shell, source bar, summary
- [x] ffmpeg status, presets
- [x] Video, Audio/Subtitle, Structure tabs
- [x] Worker, progress, cancel, resume
- [x] Settings persistence and error messages
- [x] GUI vs CLI output comparison

## Success Criteria

- A disc can be packed from open to finished file without touching the CLI.
- GUI and CLI produce equivalent output (same manifest, same track layout) for the same settings.
- Window stays responsive during a pack; cancel stops ffmpeg within a couple of seconds and leaves a resumable work dir.

## Risk Assessment

- **Logic creeping into the GUI.** Signal: a setting works in the GUI but not the CLI. Response: move it into `dvd-transcode` before merging.
- **Large structure trees** (99-title discs) slow to draw. Response: collapsed by default, rows drawn lazily.

## Next Steps

Packaging of the GUI binary is handled together with the player in phase 8.

## Result (2026-12-07)

- GUI pack of the corpus disc (fast HEVC hardware preset) from a script driving the window's own
  actions: cancel at 25 % encoding ended the job 0.10 s later; Resume reused 12 of 13 segments;
  the file passed every read-back check. A CLI `pack` with the same preset on the GUI's work folder
  reused all 13 segments (same settings fingerprint) and produced byte-identical attachments
  (manifest, overlays, IFOs, sector map) and the same track layout.
- Closing the window mid-pack left no ffmpeg running; the next start offered the unfinished pack and
  resumed it to a verified file. Settings persisted across restarts.
- Not machine-checked (need a person): native dialogs, drag and drop, responsiveness feel; see
  backlog.
