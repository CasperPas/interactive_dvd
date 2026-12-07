---
title: "InterDVD: eight-phase plan executed end to end"
date: 2026-12-07
summary: "All 8 phases of the interactive DVD-to-MKV suite implemented by per-phase subagents; Windows verified, macOS/Linux and multi-angle still open"
---

# InterDVD: eight-phase plan executed end to end

## What happened
- Plan `plans/261206-1444-interactive-dvd-to-mkv-suite` executed phase by phase with fresh subagents; controller re-ran gates and real-disc checks before each commit. 12 commits on `main` (6dd1a5b..e5e5468).
- Corpus: one disc (NEF Adv DVD, 16 titles, 2 VTS, 9 menu button sets, no angles).
- Final gates: build, 213 tests, clippy 0 warnings, fmt, `cargo deny check licenses` ok; libdvdnav trace parity 24 runs, 0 differences.

## Findings that changed the design
- Spike C: VobSub stream copy carries no palette -> packer writes `.idx` + `.sub`.
- Spike D: VLC clock freezes when a selected audio track ends early -> trailing silence padding (27 MB, 2.5 % on the real pack).
- Spike E: `libmpv2` crate is LGPL-2.1 -> own bindgen FFI in `crates/dvd-mpv-sys` (only crate with `unsafe`); Windows libmpv = zhongfly `mpv-dev-lgpl-x86_64`.
- Real pack: mpv `end` at the exact cell end stops one frame late 11/30; cell end minus 0.5 ms is exact 30/30.
- Oracle parity found one VM bug: menus must select audio stream 0 like libdvdnav.
- Player: switching tracks before an exact seek corrupts HEVC decode -> seek first, then switch.
- ffmpeg keeps one chapter per start time -> 38 chapters instead of 108 PTT entries; full tables stay in the manifest.
- Code review: work-folder resume was not bound to the source disc (could mix discs) -> `source.json` fingerprint, refusal on mismatch, CLI default work folder now `<output>.work`. Also fixed: ffmetadata control chars, per-event VM command budget, angle register overflow, sibling-encode cancel, ffmpeg child reaping.

## Decisions (user)
- Licence Apache-2.0 only, copyright Le Tuan Linh; repo github.com/CasperPas/interactive_dvd.
- libmpv FFI in its own crate `dvd-mpv-sys`.
- Commit after each phase.

## Still open
- Multi-angle disc and multi-VTS disc with differing audio sets (synthetic tests only).
- macOS `.dmg`, Linux `.AppImage` and the release workflow never ran; no LGPL libmpv source confirmed for macOS.
- Clean-machine install of the Windows `.zip`/`.msi`; window drag/resize/snap; human-eye pass against a reference player; real-time full playback in VLC.
- FFmpeg licence basis inside the Windows libmpv DLL rests on the build project's README.
- Player: strict manifest validation vs lenient; next-cell prediction on a cloned VM with timer-driven registers.
- `ak plan update --status` fails with "conflicting project identity"; status is tracked in the plan files.

## Next steps
- Source the missing discs, run the release workflow on GitHub, test packages on macOS and a clean Windows VM.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
