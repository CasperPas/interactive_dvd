---
phase: 3
title: "Packages and licences"
status: in-progress
priority: P1
effort: "1.5d"
dependencies: [1, 2]
---

# Phase 3: Packages and licences

## Overview
Put FFmpeg into the `.zip`, `.msi`, `.dmg` and `.AppImage`, with its notices and sources.

## Requirements
- Files land in the folders phase 1 looks in.
- Each package has `licenses/ffmpeg/`: LGPL 2.1 text, each codec library's licence, and `SOURCE.txt` (versions,
  SHA-256, configure line, how to replace the libraries).
- The source archive from phase 2 is published beside the packages. (The earlier decision not to mirror sources
  concerns the third-party libmpv and is unchanged.)
- The packer shows "Uses FFmpeg under the LGPL 2.1" in the ffmpeg row's hover text.

## Related Code Files
- Create: `tools/fetch-ffmpeg.ps1` (copies or downloads the built Windows FFmpeg into `third_party/ffmpeg/`, checked by SHA-256)
- Create: `packaging/FFMPEG-SOURCE.txt`, `packaging/licenses/ffmpeg/*`
- Modify: `packaging/windows/make-windows-packages.ps1`, `packaging/windows/README.txt`
- Modify: `packaging/macos/make-macos-dmg.sh`, `packaging/linux/make-linux-appimage.sh`
- Modify: `.github/workflows/release.yml`, `.gitignore` if needed

## Implementation Steps
1. Replace each "no ffmpeg in the package" guard: ffmpeg files are allowed only in the bundle folder, and
   `check-lgpl-ffmpeg` must pass there. Anything elsewhere still fails the build.
2. Windows: stage `ffmpeg/`; the `.msi` picks up staged files by itself (`Files Include="...\**"`).
3. macOS: programs and libraries under `InterDVD Packer.app/Contents/Helpers/ffmpeg/`, signed inside out; a second
   copy beside `Command line/dvd-packer-cli`.
4. Linux: copy into `usr/lib/interdvd/ffmpeg/` after linuxdeploy's first pass, so it is not mixed with
   libmpv's FFmpeg in `usr/lib`.
5. Workflow: build FFmpeg per OS (cached on the pins' hash), hand it to the package jobs, upload the source
   archive, change the release notes.

## Success Criteria
- [x] `.zip` and `.msi` (extracted with `msiexec /a`) pack a disc with `PATH` reduced to `System32`
- [ ] `.msi` upgrade over the installed 0.1.0 works (a person installs it)
- [ ] AppImage in a Debian container without ffmpeg packs a short disc; the player still plays (not run: no Docker here)
- [x] `.dmg` on the Mac packs from Finder and from the command line; signatures verify (see macos-build-handoff.md)
- [x] actionlint passes

## Risk Assessment
- `MajorUpgrade` does not replace an install of the **same** version. Signal: old files stay. Response: raise the
  workspace version to 0.2.0 for these packages (recommended anyway).
- Linux: the bundled ffmpeg loads libmpv's FFmpeg libraries. Signal: `ldd` shows `usr/lib`. Response: fix its RUNPATH.
