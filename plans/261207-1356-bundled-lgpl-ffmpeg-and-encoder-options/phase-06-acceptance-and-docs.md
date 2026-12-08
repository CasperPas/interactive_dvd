---
phase: 6
title: "Acceptance and docs"
status: partial (Windows and macOS arm64 acceptance done; Linux desktop, clean VM and .msi install not verified, see backlog)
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
- [x] Every acceptance criterion in `plan.md` ticked with evidence, or listed as not verified (the two open ones: `-buildconf` of the macOS and Linux packages, the `.msi` install; both listed in backlog)
- [x] No doc still says ffmpeg must be installed or is never bundled (grep)

## Results (2026-12-07 to 12-08, Windows 11, RTX 3060, PATH = System32)

Packages: `make-windows-packages.ps1` rebuilt from commit 740f3c7 plus the `-OutDir` fix (see the code change
below). Acceptance copies in `C:/Users/Caspe/Projects/idvd-ffmpeg-build/acceptance/`:
- `pkg/InterDVD-0.2.0-windows-x86_64.zip` 71.8 MB, SHA-256 `b4d1724676fdea28c2d12cae0d5b51adbac98b134191e2ed65f292342575e9d5`
- `pkg/InterDVD-0.2.0-windows-x86_64.msi` 58.2 MB, SHA-256 `de269eb6bfdaede49901e20b14b3db247f8e07d86e1ab5ea930bdec7dd8fe993`
- the `.msi` extracted with `msiexec /a` into `msi-extract/`; its `dvd-packer-cli.exe` matches the zip's

Checks run:
- `ffmpeg -buildconf` of the zip and the msi copies: identical, no `--enable-gpl`, `--enable-nonfree` or `--enable-version3`.
- Encoder list (`pack --list-encoders`) against direct test encodes with the bundled ffmpeg: every listed encoder
  encodes at its bit depths; the unlisted ones fail (av1 NVENC, HEVC MF, QSV, x264/x265 absent).
- Whole NEF Beginner disc, HEVC NVENC and SVT-AV1 (CLI, `PATH` = System32). Live player traces of a 40-menu-call
  script equal the CLI trace on both packages; no "Could not find ref with POC" in any log.
- GUI packs with the console-window watcher: whole disc (HEVC NVENC, 59 s), title 1 Cancel then Resume, close
  during an encode then resume, advanced options run. No new console window; no ffmpeg left after each.
- CLI Ctrl-C during an encode: cancelled, exit 1, no child left; the same command then resumes (3 reused).
- Baseline 0.1.0 work folder (copied, the original not touched): resumed with 12 of 12 finished segments reused;
  only the unfinished title-2 segment encoded again.
- Advanced options: `tune=1`, `film-grain=10`, `keyframe-seconds=5` reach ffmpeg (`-svtav1-params tune=1:film-grain=10`,
  `-g 150`); saved in the GUI settings; `tune=9`, `keyframe-seconds=0`, `bogus=1`, `film-grain=abc` refused at the
  Parsing stage with no work folder.
- Gates: `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`, `cargo test --workspace` (304 pass),
  `cargo deny check licenses`; corpus tests (parser, decode, pack) with `IDVD_CORPUS` at the NEF Beginner disc.

Code changed in this phase: `packaging/windows/make-windows-packages.ps1` normalises `-OutDir` (a relative
`..` path made the FFmpeg staging check fail); `crates/dvd-transcode/src/lib.rs` crate note on where ffmpeg comes from.
Docs: `README.md`, `docs/user-guide.md`, `docs/system-architecture.md`, `docs/deployment-guide.md`,
`docs/design-guidelines.md`, `packaging/windows/README.txt`, and the backlogs.

## Results (2026-12-08, Apple M5 Pro, macOS 27.0.1)

- macos-build-handoff.md steps 0 to 7 pass with no script change. Output went to `~/interdvd-out` instead of `dist`.
- FFmpeg 9.1: PGP signature good; no GPL, nonfree or version 3 flag; checker `PASS`.
- `.dmg`: three signatures verify; only `@rpath` and system libraries; packer minimum macOS 11.0.
- Encoders found: SVT-AV1 and HEVC VideoToolbox (8 and 10-bit), H.264 VideoToolbox (8-bit). SVT-AV1 and HEVC
  VideoToolbox packed NEF Beginner title 1 from the command line; every check `ok`. Cancel and resume: 11 of 12 reused.
- The user checked both apps by hand: no problems found.
- Found there: the work folder stayed after a successful pack. It is now removed (`--work` folders are kept).

## Risk Assessment
Intel and AMD encoders and the Windows VM may be out of reach: ship them labelled unverified, do not claim them.
