---
title: "Phase 6: Player Core"
status: todo
priority: P1
effort: "2.5w"
dependencies: [3, 5]
---

# Phase 6: Player Core

## Overview

A functional, unpolished `dvd-player`: window, libmpv video through OpenGL, interactive-file
detection, VM runtime driving mpv, menu overlays, mouse and keyboard navigation. Plain files
play without the DVD layer.

## Context Links

- Design section 7 (player), section 1 (acceptance criteria 2, 3, 4)
- Phase 1 spike results: stop mechanism (A), binding crate or own FFI (E), track id mapping (F)

## Requirements

- [ ] Open a file by argument, dialog or drag-and-drop
- [ ] Detect `DVD_INTERACTIVE_FORMAT`, load `manifest.json` and `overlays.zip` into memory without scanning the payload
- [ ] Reject a manifest whose major `format_version` is newer than supported, falling back to plain playback with a notice
- [ ] VM runtime: first play, cell sequencing, stills, button sets by time range, commands, resume, angle and stream selection
- [ ] Exact cell stop per spike A; no neighbouring-range frame visible
- [ ] Mouse hover/click on button rects; arrows + Enter; menu keys (root, title), chapter keys, angle/audio/subtitle cycling
- [ ] Seeking by the user is constrained to the current PGC's cells and disabled while buttons are shown or UOPs prohibit it

## Architecture

```text
crates/dvd-player/src/
  main.rs
  app.rs                       winit event loop, redraw scheduling
  gl_context.rs                GL context + surface (glutin), glow
  mpv/
    ffi.rs or binding re-export  per spike E
    mpv_handle.rs              init, options, commands, property get/set/observe
    mpv_renderer.rs            render context (opengl), render into the default framebuffer, update callback -> redraw
    mpv_events.rs              event pump -> PlayerEvent (time-pos, eof, pause, track-list, video params)
  container/
    matroska_probe.rs          tag check, attachment extraction (permissive EBML crate or minimal own reader)
    interactive_bundle.rs      manifest + decoded overlay textures
  dvd/
    runtime.rs                 owns dvd-core Interpreter; maps Actions -> mpv calls, mpv events -> Events
    cell_clock.rs              current cell, cell-relative time, end-of-cell detection per spike A
    track_selector.rs          manifest track numbers -> mpv aid/sid
    seek_guard.rs              user seek limits inside the current PGC
  overlay/
    video_rect.rs              video-to-window transform (letterboxing, DAR)
    button_overlay.rs          draw base + selected/activated textures; hit testing
  input/
    keymap.rs                  keys -> Event / player command
    pointer.rs                 hover and click -> ButtonSelect / ButtonActivate
  ui/
    minimal_hud.rs             egui: play/pause, seek bar, time, open file (placeholder for phase 8 OSC)
```

Frame order per redraw: mpv render -> button overlay (GL quads) -> egui.

Runtime rules
- One translation point (`runtime.rs`) between VM and mpv; the interpreter never sees mpv.
- `PlayCell` -> select tracks if the domain changed, seek to the cell's absolute start (+ offset), arm the stop mechanism at the cell's end, unpause.
- Cell end -> `Event::CellEnd`; consecutive cells that are adjacent on the timeline play through without a seek.
- Angle change mid-cell -> `SetAngle`, then `PlayCell` of the sibling cell at the same cell-relative offset.
- Activated-button image is shown briefly before its command's effect.
- Button set activation uses cell-relative time from `cell_clock.rs`, so loops and seeks need no special case.

## Related Code Files

- Create: files listed above
- Modify: `crates/dvd-core` only if the runtime exposes a missing Event/Action (keep the oracle trace green)
- Create: `crates/dvd-player/tests/` for `cell_clock`, `seek_guard`, `video_rect`, `track_selector` (pure logic)

## Implementation Steps

1. Window + GL context + libmpv render context; play a plain file with keyboard pause/seek.
2. `mpv_events.rs` and `minimal_hud.rs`.
3. `matroska_probe.rs` and `interactive_bundle.rs`; measure detection time on a large file.
4. `track_selector.rs` and `cell_clock.rs` with the spike A mechanism; test on a packed corpus file with a debug overlay showing PGC/cell/time.
5. `runtime.rs`: first play through to the main menu still.
6. `button_overlay.rs`, `video_rect.rs`, pointer and key input; walk every menu.
7. Title playback, chapter keys, menu call and resume, stills with timeout, nav timer.
8. Angle and stream switching; `seek_guard.rs`.
9. Add a `--trace` flag writing the phase 3 trace format from the live runtime; diff against the CLI trace for the generic scenarios.
10. Manual acceptance pass on every corpus disc against a reference player, on Windows and macOS; frame-capture check at cell ends. Linux is built but not part of the pass.
<!-- Updated: Validation Session 1 - verified platforms are Windows and macOS -->

## Todo

- [ ] Window, GL, libmpv rendering, plain playback
- [ ] Events and minimal HUD
- [ ] Interactive detection and bundle load
- [ ] Track selection, cell clock, exact stop
- [ ] VM runtime wiring
- [ ] Button overlay and input
- [ ] Titles, chapters, menu call/resume, stills, timer
- [ ] Angles, streams, seek guard
- [ ] Live trace and acceptance pass

## Success Criteria

- Every corpus disc: first play, all menus, all buttons, all titles reachable and behaving as in a reference player.
- Live `--trace` output equals the phase 3 CLI trace for the generic scenarios.
- Captured frames at 50 cell ends per disc show no neighbouring-range frame.
- Angle selection and mid-cell switch correct on the multi-angle disc.
- Non-interactive files play normally; detection adds no noticeable open delay.
- `cargo deny check licenses` passes for `dvd-player`.

## Risk Assessment

- **Stop mechanism less exact inside libmpv than over IPC in the spike.** Signal: wrong frame captured at cell end. Response: enable the freeze-padding fallback in the packer (phase 5 option already planned) and repack.
- **Seek latency between non-adjacent cells is visible.** Signal: audible/visible gap in PGCs with scattered cells. Response: accepted for v1 per design; note per-disc occurrences in the phase report.
- **GL context sharing between glutin, egui and mpv on macOS** (deprecated OpenGL, core profile). Signal: black video or crash on macOS. Response: test macOS at step 1, not at the end; if blocked, report to the user before investing in the remaining steps on that platform.
- **Audio track switch glitch at domain changes.** Response: mute across the switch; accepted if under about 200 ms.

## Security Considerations

Manifest and overlays come from an untrusted file: size caps on attachments and decoded
images, zip entries read by name from the manifest only, VM step budget per event to stop
infinite command loops.

## Next Steps

Phase 8 replaces `minimal_hud.rs` with the final OSC and packages the app.
