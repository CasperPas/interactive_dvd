---
phase: 5
title: "Advanced encoder options"
status: done
priority: P1
effort: "1.5d"
dependencies: [4]
---

# Phase 5: Advanced encoder options

## Overview
An Advanced section in the Video tab, matching the chosen encoder, and the same options in the CLI.

## Options offered

| Group | Options | Encoders |
|---|---|---|
| Rate control | constant quality, or average bitrate (kbit/s) with maximum | all but FFV1; bitrate only where supported |
| Keyframes | longest distance in seconds (cell starts are always added) | all but FFV1 |
| Frames | B-frames, B-frames as reference, reference frames | NVENC, QSV, AMF, VAAPI where supported |
| Look-ahead | frames | NVENC, QSV, SVT-AV1 |
| Adaptive quantisation | spatial, temporal, strength | NVENC, AMF, SVT-AV1 |
| NVENC | tune, multipass, GPU number | NVENC |
| SVT-AV1 | tune, film grain, film grain denoise, sharpness, tiles | SVT-AV1 |
| libvpx | deadline, CPU use, row threads, alt-ref | VP9 |
| x265 / x264 | tune, profile, `x265-params` / `x264-params` | own ffmpeg |
| Extra options | `name=value` lines | all |

## Requirements
- `VideoSettings` gets `advanced: BTreeMap<String, String>` with `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`:
  empty means today's fingerprint and arguments exactly.
- The encoder table lists `OptionSpec`s: id, label, help, kind (integer range, choice, switch, text), arguments. GUI,
  CLI and checks all read this table.
- Extra options: each name must appear in `ffmpeg -h encoder=<name>`, or in a short list of generic ones. Each becomes
  exactly two arguments (`-name`, `value`), never shell text. Refused: anything that sets codec, pixel format, GOP type,
  forced keyframes, frame timing, pass logs or files; the same inside `svtav1-params`, `x265-params` and `x264-params`.
- Values other than default are marked; "Reset to defaults". Choices are remembered per encoder while the window is open.
- "Test settings" runs the phase 4 probe with these options. Start runs it too and shows ffmpeg's own message on failure.
- Editing an option clears the preset name, as other edits do.

## Window

```text
Encoder        [ HEVC - NVIDIA NVENC        v ]   Detect again
Quality        ----o---------  24    lower is better and larger
Speed preset   [ p5 v ]
10-bit [ ]     Deinterlace ( ) off ( ) yadif (o) bwdif     Upscale [ ]

v Advanced (2 changed)                        Reset to defaults
   Rate control    (o) quality  ( ) bitrate [    ] kbit/s
   Keyframe every  [ 10 ] s
   B-frames        [ 3 ]        Look-ahead  [ 32 ]  *
   Spatial AQ [x] *             Temporal AQ [ ]
   Extra options   [                        ]
   [ Test settings ]  Works with this encoder
> Not available here (6)
```

## Related Code Files
- Create: `crates/dvd-transcode/src/encoder_options.rs`, `extra_encoder_options.rs`
- Create: `crates/dvd-packer-gui/src/panels/advanced_video.rs`
- Modify: `encode_settings.rs`, `ffmpeg_command.rs`, `encode_presets.rs` (`check_settings`), `encoder_probe.rs`
- Modify: `panels/video_tab.rs`, `app_state.rs`, `worker.rs`, `automation_script.rs` (`encoder`, `advanced <id>=<value>`, `test-settings`)
- Modify: `pack_args.rs`: `--encoder-option ID=VALUE` (repeatable), `--list-encoder-options [CODEC]`

## Implementation Steps
1. Table, argument output and checks, with tests per encoder.
2. Extra options: parser, help-text reader, refusal list, tests with hostile input.
3. CLI options.
4. Window section (theme constants only), script commands, screenshots.
5. Probe with options; the check before Start.

## Success Criteria
- [x] No advanced option: arguments and fingerprint as before (test). Evidence: `cargo test --workspace` 303 passed,
  0 failed; `encoder_argument_pins.rs` and `default_encode_fingerprint_is_pinned` pass unchanged.
- [x] For NVENC and SVT-AV1 each option is accepted by the bundled ffmpeg; film grain and bitrate visibly change the
  result. Evidence: `IDVD_FFMPEG=<LGPL 9.1 bin> cargo test -p dvd-transcode --test encoder_option_names_real_ffmpeg`
  (51 names checked). The GPL build also passes (58 names). Encodes of a 1 s testsrc2 clip with `libsvtav1`: no
  grain 137982 bytes, `film-grain=20` 141779 bytes; `-b:v 800k` 164842 bytes, `-b:v 2000k` 318900 bytes. `hevc_nvenc`
  with the phase options runs (140404 bytes). AV1 NVENC not run (no capable device on this PC).
- [x] Changing an option re-encodes; restoring it reuses nothing stale. Evidence: title 1 packed with SVT-AV1
  options, then with no options in the same work folder: "segments encoded 11, reused 0"; options again:
  "segments encoded 11, reused 0".
- [x] Refused: `force_key_frames`, `f`, `i`, `pass`, unknown names, out-of-range values, with clear messages.
  Evidence: `pack --encoder-option` gives "force_key_frames is refused: it changes where the keyframes go", "f is
  refused: it sets the output format", "i is refused: it names an input", "pass is refused: it reads or writes pass
  logs", "nosuchoption is not an option of svt-av1: ffmpeg -h encoder=libsvtav1 does not list it", "Film grain: 99
  is outside 0 to 50". Each exits 1 before the work folder is created.
- [x] A window pack and the CLI pack with the same options use the same arguments. Evidence: CLI pack with
  `--quality 32 --speed 6 --deinterlace bwdif --ten-bit false` and four options wrote 11 segments; the window
  (same settings, Start) then reported "segments_encoded: 0, segments_resumed: 11" for the same work folder.

## Risk Assessment
- Options that hide keyframes (open GOP, intra refresh). Covered by the refusal list, the probe's keyframe check and
  the existing check after each segment.
- Option names differ in a user's own ffmpeg. The probe reports ffmpeg's message before the pack starts.
