---
phase: 4
title: "Encoder detection"
status: done
priority: P1
effort: "1.5d"
dependencies: [1]
---

# Phase 4: Encoder detection

## Overview
Offer every encoder that works on this machine, tested the way a real pack uses it.

## Encoder list

| Format | Hardware | Software |
|---|---|---|
| AV1 | NVENC, QSV, AMF, VAAPI, Media Foundation | SVT-AV1 |
| HEVC | NVENC, QSV, AMF, VAAPI, VideoToolbox, Media Foundation | x265 (own ffmpeg only) |
| H.264 | NVENC, QSV, AMF, VAAPI, VideoToolbox, Media Foundation | x264 (own ffmpeg only) |
| VP9 | QSV, VAAPI | libvpx |
| FFV1 (lossless, very large) | - | ffv1 |

## Requirements
- `VideoCodec` becomes table-driven: one `EncoderSpec` per encoder (name, ffmpeg name, format, hardware kind,
  quality range and default, speed presets, 8/10-bit pixel formats, keyframe arguments, device arguments).
  Existing serialized names do not change.
- Probe result: usable (8-bit, 10-bit) or a reason: not in this ffmpeg, no device/driver, forced keyframes ignored, timed out.
- The probe uses the real `video_codec_args`, 720x480, about 1 s, one forced keyframe mid-way, and checks that
  keyframe with ffprobe. Today's probe (320x240, one frame) misses 10-bit and keyframe faults, and those
  only show after a whole segment has been encoded.
- At most 4 probes at once, 10 s limit each; the window stays responsive. Only encoders ffmpeg lists are probed.
- 10-bit is off and explained where the encoder cannot do it.

## Related Code Files
- Create: `crates/dvd-transcode/src/encoder_catalog.rs`, `encoder_probe.rs`
- Modify: `encode_settings.rs`, `encode_presets.rs`, `ffmpeg_command.rs`, `ffmpeg_locator.rs`, `segment_encoder.rs`
- Modify: `dvd-packer-gui/src/loaded_data.rs`, `app_state_updates.rs`, `panels/video_tab.rs`
- Modify: `dvd-packer-cli/src/commands/pack_args.rs`, `pack.rs` (`--list-encoders`)
- Tests: `ffmpeg_arguments.rs`, `chapters_and_presets.rs`, `app_state_transitions.rs`

## Implementation Steps
1. First, pin today's arguments and serialized settings of all 9 codecs in tests.
2. Move them into the table; those tests must pass unchanged, except for the faults in step 3.
3. Fix on the way, each with a test: AMF lacks `-forced_idr 1`; QSV is given `yuv420p`, which it does not take (`nv12`);
   `software_fallback` of HEVC names x265 (now SVT-AV1).
4. Add the new encoders. VAAPI needs `-vaapi_device` and `format=nv12|p010,hwupload` at the end of the filter chain.
5. Write the probe; replace the repeated `encoder_usable` calls by one result kept in `FfmpegTools`.
6. `Balanced Upscale` -> SVT-AV1 10-bit CRF 24. A saved x265 setting without x265 uses the existing
   "switched to a preset" notice; resuming such a pack says to choose the ffmpeg it was started with.
7. GUI combo box grouped Hardware / Software ("HEVC - NVIDIA NVENC"); a closed "Not available here" list with reasons; "Detect again".
8. CLI `--list-encoders`: name, 8/10-bit, or the reason.

## Success Criteria
- [x] This PC: HEVC and H.264 NVENC and the software encoders usable; AV1 NVENC, QSV, AMF listed with a reason.
  Evidence: `dvd-packer-cli pack --list-encoders --ffmpeg C:/Apps/ffmpeg/bin`. HEVC NVENC 8/10-bit, H.264 NVENC
  8-bit only (table has no 10-bit H.264 NVENC), svt-av1, x265, x264, vp9, ffv1 8/10-bit. AV1 NVENC "No capable
  devices found", AV1 QSV "Error creating a MFX session", AV1 AMF "AMFQueryVersion failed".
- [x] Every usable encoder packs a short part of the disc with all cell-start keyframes. Evidence: title 1 of
  `F:/Oxford - New English File/Beginner/NEF Begginer/VIDEO_TS` (11 cells) packed with svt-av1 (8/10), x265,
  x264, vp9, ffv1, hevc-nvenc (8/10), h264-nvenc, h264-mf; every run exit 0 and the pack's check
  "every cell start (11) is a video keyframe; missing []". Independently: the manifest's 11 cell starts all appear
  in the ffprobe keyframe list of the svt-av1 output.
- [x] Old settings files load (pinned JSON loads back unchanged, `encoder_argument_pins.rs`); the default
  fingerprint is byte-identical (`default_encode_fingerprint_is_pinned`, `job_segments.rs`).
- [x] Detection under 10 s here: 5.4 to 5.8 s for all 24 encoders (CLI and GUI "ready" at 5.2 s).
- [ ] The window does not freeze: detection runs on a worker thread, but no manual interaction was measured while
  it ran (only the automation script's wait and screenshot).

## Verification
- Workspace tests: 274 passed (baseline 249). Clippy `-D warnings` and `cargo fmt --check` clean on Windows; Linux
  clippy clean for `dvd-transcode`. macOS and the Linux packer CLI/GUI not compiled (see backlog).
- Pinned arguments changed (each with its own test in `encoder_argument_fixes.rs`): AMF gains `-forced_idr 1`;
  QSV 8-bit `-pix_fmt` is `nv12`. Hardware fallback is SVT-AV1 (`chapters_and_presets.rs` assertion updated).
- Keyframe faults found by the probe on this PC: FFV1 ignored the forced keyframe with its default GOP; now `-g 1`.

## Risk Assessment
- Encoders this PC cannot run (QSV, AMF, VAAPI) have only argument tests. The probe protects users: a wrong argument
  hides the encoder. List them as unverified in the docs.
- A hung driver. Signal: timeout. Response: kill the child, report "timed out".
