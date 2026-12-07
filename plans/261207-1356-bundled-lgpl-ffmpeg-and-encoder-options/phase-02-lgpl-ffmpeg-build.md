---
phase: 2
title: "LGPL FFmpeg build"
status: done
priority: P1
effort: "2d"
dependencies: []
---

# Phase 2: LGPL FFmpeg build

## Overview
One script builds a pinned, LGPL 2.1+ FFmpeg for Windows, macOS and Linux, plus its source archive.

## Requirements
- `ffmpeg`, `ffprobe` and shared `libav*`/`libsw*`. Fixed flags: `--enable-shared --disable-static
  --disable-autodetect --disable-network --disable-doc --disable-debug --disable-ffplay`.
- Never `--enable-gpl`, `--enable-nonfree`, `--enable-version3`.
- Needed parts: demuxers concat, mpeg, matroska, vobsub; muxers matroska, ffmetadata; lavfi input (`color`,
  `anullsrc`); filters yadif, bwdif, scale, pad, setdar; encoders aac, flac, libopus. None is GPL.

| | Windows | macOS | Linux |
|---|---|---|---|
| Software video | libsvtav1, libvpx-vp9, ffv1 | same | same |
| Hardware video | NVENC, QSV (libvpl), AMF, Media Foundation | VideoToolbox | NVENC, QSV, VAAPI |
| Audio | libopus, aac, flac | same | same |

Licences: SVT-AV1 BSD-3-Clause-Clear, libvpx and libopus BSD, libvpl, nv-codec-headers and AMF headers MIT.
Confirm each from the pinned source's own licence file.

## Architecture
`tools/make-lgpl-ffmpeg.sh TARGET PREFIX`, `TARGET` = `native` or `win64`. `win64` cross-compiles with
mingw-w64 in a pinned Debian container. There is no Docker engine on this PC: the builds ran in
the `neomed` Docker context (the user's Linux server) under explicit CPU and memory limits, one container
at a time. The codec libraries are linked statically into `libavcodec`; FFmpeg itself stays shared and replaceable.
AV1 decoding uses dav1d (static, `--enable-libdav1d`) because FFmpeg's native AV1 decoder is hardware-only.
The Linux bundle's libraries are relative (`$ORIGIN/../lib`). The win64 bundle's DLLs resolve from its own `bin`
or the system set only (checked in the container).

## Related Code Files
- Create: `tools/make-lgpl-ffmpeg.sh`, `tools/ffmpeg-win64.Dockerfile`, `tools/ffmpeg-pins.sh`
- Create: `tools/check-lgpl-ffmpeg.sh` (checks below; run by every package script)

## Implementation Steps
1. Pick the newest FFmpeg 9.1.x on ffmpeg.org and check its signature; pin every source by version and SHA-256.
2. Build native Linux in a container first (fastest feedback), then `win64`, then macOS on the Mac.
3. Static runtime for mingw (`-static-libgcc`, static winpthread/libstdc++), so no extra DLLs are needed.
4. Unix: relative library paths (`$ORIGIN/../lib`, `@loader_path/../lib`).
5. Check script: `-buildconf` has no forbidden flag; `-L` says LGPL 2.1; all needed parts listed; libraries
   resolve only to the bundle or the system.
6. Write `ffmpeg-sources-<version>.tar.xz`: all pinned sources, patches and the scripts.

## Success Criteria
- [x] `win64` runs on this PC with an empty `PATH`; `hevc_nvenc` and `h264_nvenc` encode (RTX 3060; checked on the clean rebuild)
- [x] `FfmpegTools::locate` accepts it, and the NEF Beginner disc packs with SVT-AV1 and with HEVC NVENC
  (bundle given with `--ffmpeg`, which goes through `locate`; before the clean rebuild. The packages repeat it as the bundled copy)
- [x] The check script passes on win64 and Linux; it fails on the gyan.dev GPL build (4 failed checks, exit 1)
- [x] A clean rebuild from the source archive works (win64 and Linux x86_64, both PASS)

## Result
- Source archive `ffmpeg-sources-9.1.tar.xz` (SHA-256 `9fd3d2eeb965ba3f80f8ffcfbc1c542888f939fe29c74951cafc5b21214c4bb5`); its `SHA256SUMS` verified.
- Clean rebuilds: win64 and Linux x86_64 exit 0; Linux bundle tar SHA-256 `88dd194ab7177d42fd52579863775281fa7531ed2bd0bcc255a04cd13c7ec8b0`.
- Host check on the clean win64 bundle with `--skip-library-check`: PASS. Its DLL-import step needs `objdump`, absent on this Windows host; the in-container check ran it and passed.
- macOS: not built. Desk-checked only.

## Risk Assessment
- FFmpeg 9.1 behaves differently from the tested 2024-10 build (timestamps, pixel format choice). Signal: pack
  verification or keyframe check fails. Response: fix the arguments. 9.1 is the user's choice: **ask before** pinning another version.
- Cross-building libvpl fails for more than half a day. Response: pin a BtbN `lgpl-shared` month-end build for
  Windows. That is LGPL 3 and other people's configuration, so **ask the user first**.
