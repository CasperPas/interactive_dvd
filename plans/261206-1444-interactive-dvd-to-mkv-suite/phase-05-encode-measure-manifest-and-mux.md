---
title: "Phase 5: Encode, Measure, Manifest and Mux"
status: completed
priority: P1
effort: "2w"
dependencies: [3, 4]
---

# Phase 5: Encode, Measure, Manifest and Mux

## Overview

Turn the extraction work directory into the final `.mkv`: encode each segment with ffmpeg,
measure real cell timestamps, finish the manifest, and mux video, per-domain audio/subtitle
tracks, chapters, tags and four attachments. Delivers `dvd-packer-cli pack`.

## Context Links

- Design sections 4 (steps 5 to 8), 5 (container), 6 (manifest)
- Phase 1 spike results: mux strategy (B), subtitle path (C), sparse tracks (D), freeze padding (A)

## Requirements

- [x] ffmpeg/ffprobe discovered on PATH or from `--ffmpeg <path>`; version and needed encoders checked up front with a clear error
- [x] Video: AV1 (SVT-AV1, hardware) or HEVC (x265, hardware); CRF/preset; deinterlace `yadif`/`bwdif`/off; keyframe at every cell start
- [x] Audio: AC3/DTS copy, LPCM to FLAC, optional Opus/AAC re-encode; cut only at segment boundaries
- [x] Audio tracks padded with silence (same codec, rate and layout) from the end of their data to the end of the timeline (spike D: VLC's clock freezes when a selected track's data ends; leading gaps are fine)
- [x] Title subpictures: `.sub` (subpicture stream copied with `-f vob`) plus a generated `.idx` carrying the PGC palette, muxed by ffmpeg (spike C: a direct stream copy has no CodecPrivate palette)
- [x] Native storage resolution and DAR by default; optional upscale preset; pad only when the disc mixes aspect ratios; button rects and overlays transformed to match
- [x] Timeline built from measured timestamps of the encoded output, never from IFO times
- [x] Output carries tag `DVD_INTERACTIVE_FORMAT=1.1`, chapters for every title, and `manifest.json`, `overlays.zip`, `ifo.zip`, `sector-map.json`
- [x] Progress reported as typed events over a channel (reused by the GUI); cancel and resume supported per segment
- [x] Structure options: skip selected titles/PGCs and retarget first play (design v1.0 section 5.3 inspector feature)

## Architecture

```text
crates/dvd-transcode/src/
  ffmpeg_locator.rs        find binaries, parse -version, -encoders
  encode_settings.rs       VideoSettings, AudioSettings, presets (Archival AV1 10-bit, Fast HEVC Hardware, Balanced Upscale)
  ffmpeg_command.rs        argument builders (no shell strings)
  segment_encoder.rs       one segment -> video file + one file per audio/subtitle stream
  silence_padding.rs       trailing silence per audio track up to the timeline end
  vobsub_pair.rs           title subpicture stream -> .sub + .idx (uses the phase 4 vobsub writer)
  progress_parser.rs       ffmpeg -progress pipe -> events
  timestamp_probe.rs       ffprobe packet timestamps -> exact cell start/end per segment
  timeline_builder.rs      concatenate segments in disc order -> absolute cell ranges
  chapters.rs              ffmetadata chapters from titles' PTT entries
  matroska_mux.rs          final mux: one ffmpeg call (spike B passed with 38 inputs)
  job.rs                   PackJob: plan -> extract -> encode -> measure -> manifest -> mux; work dir, resume state

crates/dvd-core/src/manifest/
  finalize.rs              sector-unit navigation manifest + timeline + track numbers + button times -> final manifest
  validate.rs              every cell_ref resolves, every track exists, every overlay file exists,
                           VM dry run from first play reaches a still or a title

crates/dvd-packer-cli/src/commands/pack.rs
```

Mux layout: video = concat of segment video files (stream copy); each (domain, physical
stream) becomes one track whose pieces are placed at their segments' timeline offsets;
menu-first disc order (VMGM, then per VTS: menus, titles).

Mux details from spike B: ffmpeg maps one input to one track, so a track's pieces are
concatenated (concat demuxer, stream copy) into one file and placed with a single `-itsoffset`.
Attachments need explicit `-metadata:s:t:N mimetype=… filename=…` (otherwise the full input
path becomes the name). Global tags come from the ffmetadata input and carry no explicit
TargetTypeValue (Matroska default 50). Run ffmpeg with the work dir as cwd and short relative
input names to stay under the Windows 32 767-character command-line limit.

Track numbers written by the muxer are read back with ffprobe and stored in
`manifest.tracks`, so the manifest never assumes numbering.

## Related Code Files

- Create: files listed above
- Modify: `crates/dvd-core/src/manifest/*` (finalisation fields)
- Create: `docs/manifest-format.md` (schema reference for format 1.1)
- Modify: `README.md` (usage of `pack`)

## Implementation Steps

1. `ffmpeg_locator.rs`, `ffmpeg_command.rs`, `progress_parser.rs`.
2. `segment_encoder.rs`: video with `-force_key_frames` at cell offsets from the segment JSON; verify keyframe placement with ffprobe.
3. Audio and subtitle handling per the spike decisions (trailing silence padding, `.idx`/`.sub` with PGC palette); A/V sync check at segment joins on a corpus disc.
<!-- Updated: spike results 2026-12-06 - sparse-track fallback and VobSub idx/sub path taken -->
4. `timestamp_probe.rs` and `timeline_builder.rs`; assert every cell start is a keyframe timestamp.
5. Aspect/resolution handling, upscale preset, rect and overlay transform.
6. `chapters.rs`, `matroska_mux.rs`, tags and attachments.
7. `finalize.rs` and `validate.rs`; `pack` fails if validation fails.
8. `job.rs` with work-dir resume and cancel; parallel segment encodes bounded by a `--jobs` option.
9. Structure options (skip titles, retarget first play); validation must still pass.
10. Pack every corpus disc; check criteria below; rerun spikes A, C, D on real output.
11. Write `docs/manifest-format.md`.

## Todo

- [x] ffmpeg discovery and command builders
- [x] Segment encode (video, audio, subtitles) with progress
- [x] Timestamp probe and timeline
- [x] Aspect, resolution, upscale
- [x] Chapters, tags, attachments, mux
- [x] Manifest finalise and validate
- [x] Job orchestration, resume, cancel
- [x] Structure options
- [x] Corpus packs verified; manifest format doc

## Success Criteria

<!-- Updated: 2026-12-07 - results: plans/reports/spike-rerun-real-pack-261207.md and backlog.md (encode, measure, manifest and mux) -->

- Each corpus disc packs to one `.mkv` that plays start to end in VLC and mpv, in sync, with chapters.
- `ffprobe` shows the tag and four attachments; attachments extract byte-identical to the source IFOs.
- Every manifest cell start equals a video keyframe timestamp.
- Rebuilding the manifest from `ifo.zip` + `sector-map.json` + measured timeline reproduces `manifest.json`.
- Interrupting and rerunning `pack` resumes without re-encoding finished segments.

## Risk Assessment

- **ffmpeg mux unwieldy or wrong** (spike B passed on synthetic data, fails on real discs with dozens of segments). Signal: wrong offsets or dropped tracks in the first real pack. Response: switch to the Rust muxer fallback; replan +1w.
- **Sync drift at segment joins** (audio frame vs video frame boundaries). Signal: measured A/V offset above 40 ms at any join. Response: carry per-segment audio start offset from the segment JSON into the mux offsets instead of assuming alignment.
- **Soft-telecined or mixed content yields variable frame timing.** Response: keep source timestamps (no forced constant rate) unless the user picks a deinterlace/IVTC option; timeline is measured, so the manifest stays correct.
- **One-frame still cells dropped or merged by the encoder.** Signal: validation finds a zero-length cell. Response: freeze padding to a minimum cell duration.
- **No multi-VTS disc with differing audio sets in the corpus (confirmed).** Per-domain track layout is exercised only by menu-vs-title differences until one is sourced; report it as unverified rather than passed.
<!-- Updated: Validation Session 1 - corpus gap -->
- **Silence padding inflates file size** (one padded track per (domain, stream)). Signal: padding above about 10% of the output size on a corpus disc. Response: pad at the lowest legal bitrate of the track's codec; check mid-track bitrate change plays in VLC and mpv first.
- **Hardware encoder absent.** Response: preset list is filtered by `-encoders`; software fallback named in the error.

## Security Considerations

ffmpeg is invoked with an argument vector, never through a shell; paths from the disc are
never used as output names.

## Next Steps

Unblocks phase 6 (player needs real files) and phase 7 (GUI wraps `PackJob`).
