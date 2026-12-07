---
phase: 4
title: "Encoder detection"
status: pending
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
- [ ] This PC: HEVC and H.264 NVENC and the software encoders usable; AV1 NVENC, QSV, AMF listed with a reason
- [ ] Every usable encoder packs a short part of the disc with all cell-start keyframes
- [ ] Old settings files load; the default fingerprint is byte-identical to today's (test)
- [ ] Detection under 10 s here; the window does not freeze

## Risk Assessment
- Encoders this PC cannot run (QSV, AMF, VAAPI) have only argument tests. The probe protects users: a wrong argument
  hides the encoder. List them as unverified in the docs.
- A hung driver. Signal: timeout. Response: kill the child, report "timed out".
