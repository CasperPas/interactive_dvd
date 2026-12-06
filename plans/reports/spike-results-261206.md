# Spike Results (Phase 1, steps 4–11)

Date: 2026-12-06. Host: Windows 11, mpv 0.42.0 (scoop `extras/mpv`), VLC 3.0.24, ffmpeg 2024-10
gyan.dev full, MKVToolNix 104.0 (scoop, for `mkvinfo`/`mkvmerge`/`mkvextract`), Python 3.14 + Pillow.
Scripts archived in `spikes/` (no media). All generated media lived in `spikes/out/` (git-ignored, deleted)
or the session scratch dir (disc-derived files, deleted).

## Summary

| Spike | Decision |
|---|---|
| A exact cell stop | **Chosen: set mpv `end` at runtime + `keep-open=yes`.** 50/50 exact. No freeze padding. |
| B mux | **Chosen: one ffmpeg call.** 38 inputs, offsets/tags/chapters/attachments correct. No Rust muxer. |
| C VobSub palette | **Fallback: packer writes `.idx` (PGC palette) + `.sub`, ffmpeg muxes the pair.** Direct copy has no CodecPrivate. |
| D sparse tracks | **Fallback (narrowed): pad audio with silence after each track's data to the timeline end.** VLC clock freezes when a track's data ends; leading gaps are clean. |
| E libmpv licensing | **LGPL libmpv: sourced prebuilt (zhongfly/mpv-winbuild `mpv-dev-lgpl-x86_64`). Binding: fallback, own `bindgen` FFI** (`libmpv2` is LGPL-2.1). |
| F track id mapping | **Chosen: `track-list[].src-id` = Matroska TrackNumber.** Per-type order not needed. |

## Step 4: synthetic test media

`spikes/make_test_media.py` → `test.mkv`: 12 segments × 25 frames @ 25 fps, 640×360, each its own background
colour plus a `testsrc` inset, encoded separately with libx264 (`-bf 2`, `-force_key_frames 0`), joined by
concat-demuxer stream copy. Every frame carries its global frame number as drawtext **and** a 12-bit
pixel-coded counter (white/black 24 px boxes) with always-white/always-black reference boxes as threshold.
Two AC3 tracks: `early` (440 Hz) data in [0, 6) s, `late` (880 Hz) muxed with `-itsoffset 6`, data in [6, 12) s.

Evidence: keyframes at 0,1,…,11 s (`ffprobe -skip_frame nokey`); `late` first packet pts 6.000, `early` last
packet 5.989; decoder (`spikes/frame_code.py`) checked against all 300 decoded frames: **0 mismatches**;
visual check of frame 48 (text "48", bits 4+5 set).

## Spike A: exact cell stop

Script: `spikes/spike_a_cell_stop.py` (JSON IPC over named pipe; `--keep-open=yes --hr-seek=yes --aid=no --vo=gpu`).
Per iteration: random segment 0..10, `seek <start> absolute+exact`, play, wait for the mechanism to stop,
`screenshot-to-file <png> video`, decode counter. Expected = segment's last frame. 50 iterations each, fixed seed.

```
end_runtime:   exact 50/50; delta {0: 50};   elapsed min/median/max 0.947/0.99/1.115 s
loadfile_end:  exact 50/50; delta {0: 50};   elapsed 0.944/0.978/1.099 s
ab_loop:       exact 0/50;  delta {-24: 50}; elapsed 0.942/0.949/1.068 s
poll_time_pos: exact 50/50; delta {0: 50};   elapsed 0.94/0.942/1.084 s   (baseline, client-side pause)
```

- `end_runtime`: `set_property end <segment end>` while paused, then seek + unpause. mpv pauses at the end
  (keep-open) on the segment's last frame; `time-pos` = end − 1 frame (e.g. 7.96 for end 8.0). Elapsed ≈ 1 s
  proves it really played the segment. Runtime changes of `end` take effect without reload.
- `loadfile_end`: `loadfile <file> replace -1 start=..,end=..,pause=no`: also exact, but reloads the file per cell.
- `ab_loop`: jumps back to A at B (held frame = segment's first frame); a loop, not a stop. Rejected.
- `poll_time_pos` was exact here only because 5 ms polling beats a 40 ms frame; it is racy and not chosen.

**Decision: chosen mechanism = runtime `end` property with `keep-open=yes` (cell end = `end`, detect via
`eof-reached`/`pause`).** Freeze padding not needed. Recheck on real HEVC/AV1 output in phase 5/6 (risk already in phase 6).

## Spike B: one-call mux

Script: `spikes/spike_b_mux.py`. One ffmpeg call: `test.mkv` video + 36 AC3 inputs (12 "domains" × 3 streams,
each `-itsoffset <domain start>`, data only in its domain's 1 s range) + ffmetadata input (global
`DVD_INTERACTIVE_FORMAT=1.1`, `DVD_SOURCE_TITLE`, 4 chapters) = **38 inputs**, `-map_metadata`/`-map_chapters`,
`-c copy`, 4× `-attach` with `-metadata:s:t:N mimetype=… filename=…`. Command line 5 392 chars.

```
streams: {'attachment': 4, 'audio': 36, 'video': 1}
format tags: {'DVD_SOURCE_TITLE': 'SPIKE_DISC', 'DVD_INTERACTIVE_FORMAT': '1.1', ...}
chapters: [('0.000000','Chapter 1'), ('3.000000','Chapter 2'), ('6.000000','Chapter 3'), ('9.000000','Chapter 4')]
attachments: manifest.json application/json, overlays.zip application/zip, ifo.zip application/zip, sector-map.json application/json
audio first-packet offsets: 36/36 correct
mkvmerge -i: "Global tags: 3 entries", "Chapters: 4 entries", Attachment IDs 1–4 with names/MIME
mkvinfo: global Tag has an empty Targets master (TargetTypeValue omitted = spec default 50)
mpv: metadata {'DVD_INTERACTIVE_FORMAT': '1.1', ...}, chapters 4, 37 tracks
```

Findings for phase 5: (1) without `filename=` ffmpeg stores the full input path as the attachment name;
(2) ffmpeg writes no explicit TargetTypeValue for global tags; readers must treat a missing value as 50;
(3) one input = one track, so a track made of several segment pieces is concatenated first (concat demuxer,
copy) and then placed with one `-itsoffset`; (4) Windows command line limit 32 767 chars ≈ 140 chars/input
at these path lengths: run ffmpeg with the work dir as cwd and short relative names.

**Decision: chosen mechanism = single ffmpeg mux call.** Rust muxer fallback not needed.

## Spike C: VobSub palette

Scripts: `spikes/spike_c_vobsub.py`, `spikes/spike_c_render.py`. Source: test disc `VTS_02_1.VOB`
(dvd_subtitle 0x20), read-only, 90 s from 60 s; outputs in scratch (deleted). PGC 1 palette parsed from
`VTS_02_0.IFO` (VTS_PGCIT → PGC + 0xA4, YCrCb → RGB BT.601).

1. Direct copy `ffmpeg -fflags +genpts -ss 60 -i VOB -t 90 -map 0:v -map 0:s:0 -c copy direct.mkv`
   (without `+genpts`: "Can't write packet with unknown timestamp"). `mkvinfo`: `S_VOBSUB` with **no
   CodecPrivate**; `mkvextract` idx has no `size`/`palette`.
2. idx/sub: `.sub` = `ffmpeg … -map 0:s:0 -c copy -f vob subs.sub`; `.idx` written by the script (`size`,
   `palette` = PGC palette, `timestamp`/`filepos` per SPU start pack; timestamps shifted by the vob muxer's
   0.5 s preload, matched to the video to ±1 ms; 20/20 entries). `ffmpeg -i direct.mkv -i subs.idx -map 0:v
   -map 1:s -c copy withpal.mkv` → CodecPrivate 150 bytes with `size: 720x480` and the 16-entry palette.
3. Rendering (screenshots at 7, 8, 10, 14 s and VLC `soverlay` transcode):
   - reference (ffmpeg dvdsub decoder `-ifo_palette`): white text on black box;
   - mpv `withpal.mkv`: white on black (box ≈ (17,17,18) = palette entry 1 `101010`) — **correct**;
   - mpv `direct.mkv`: black text on white box — **wrong** (default palette);
   - VLC `withpal.mkv` correct; VLC `direct.mkv` also looked right, by luck of this disc's grey palette.
   - Discriminating test: same `.sub` with a vivid replacement palette in `.idx` → both mpv and VLC drew
     yellow text (entry 3) on green box (entry 1). Both players honour the CodecPrivate palette.

**Decision: fallback = packer writes `.idx` (PGC palette, timestamps, file positions) + `.sub` per title
subpicture stream and lets ffmpeg mux the pair.** The `.sub` can be produced by `ffmpeg -c copy -f vob`;
an own `.sub` writer is optional. Makes the phase 4 `vobsub_writer.rs` (conditional) required.

## Spike D: sparse tracks

Scripts: `spikes/spike_d_sparse_mpv.py` (IPC, `--ao=null`), `spikes/spike_d_sparse_vlc.py` (rc interface on
127.0.0.1, `--vout=dummy --gain=0`, real WASAPI output, whole-second clock).

mpv (time-pos/audio-pts traced every 0.25 s): all scenarios clean.
- Seek into the selected track's gap: clock 1.0×, no audio, no stall. Switching to the other track: audio
  within 0.25 s, in sync (e.g. 3.80/3.76).
- Playing across a track's data start (4.5 → 6): audio-pts appears at 6.06 with time-pos 6.08.
- Playing across a track's data end: audio stops, video continues at 1.0×.

VLC:
- Start in the selected track's gap (2 s) and play across the data start: clock advances normally (`[4,5,6,6,7,8,9]`).
- **Play across the selected track's data end (early track from 4 s): `get_time` frozen at 5 for ≥ 5 s,
  reproduced 3×.** Playback itself continued: `--play-and-exit` from 4 s ended after 8.5 s wall (8 s media)
  for both tracks. Switching to the other track does not unfreeze the clock; a seek does.
- Same scenario on a copy whose early track is padded with AC3 silence to 12 s: clock advances
  `[5,6,7,7,8]`, track switch works. Padding removes the glitch.
- VLC log errors "too low audio sample frequency (0)" / "failed to create audio output" also appear on a
  dense control file: decoder probing noise, not caused by sparseness.

**Decision: fallback = silence padding, narrowed by evidence to the trailing gap: each audio track is padded
with silence (same codec/layout) from its last data to the timeline end; leading gaps stay sparse.**
`dvd-player` (libmpv) needs no padding; this is for plain VLC playback (acceptance criterion 5).

## Spike E: libmpv licensing

Sources checked 2026-12-06:
- crates.io API `libmpv2`: **licence LGPL-2.1**, v7.0.1 (2026-11-07), repo kohsine/libmpv-rs. Not permissive;
  also blocked by `deny.toml` (LGPL denied for linked crates).
- mpv headers `client.h`, `render.h`, `render_gl.h`, `stream_cb.h` (master): **ISC** ("the client API is
  licensed under ISC … to enable other wrappers outside of mpv").
- Windows LGPL builds: zhongfly/mpv-winbuild publishes `mpv-dev-lgpl-x86_64-<date>.7z` (also `-v3`,
  `aarch64`) daily; latest `2026-12-06-2a106158fb`. README: "libmpv under LGPLv2.1+ … statically links to
  ffmpeg under LGPLv3", with a not-a-lawyer disclaimer. shinchiro/mpv-winbuild-cmake: only GPL `mpv-dev`.
  Kosm8/mpv-winbuild: README mentions LGPL, but no releases returned by the API.
- Downloaded the zhongfly LGPL archive to scratch: `libmpv-2.dll` (102.6 MB), `libmpv.dll.a`, ISC headers.
  Embedded meson options in the DLL: `-Dgpl=false … -Dcplayer=false -Dlibmpv=true … -Ddvdnav=disabled`.
  ffmpeg configure line not embedded (LGPLv3 claim not checked independently). Loading the DLL in-process
  was not run here (the sandbox blocked running the downloaded binary).

No MSYS2 build needed, so the two-day risk in phase 1 does not apply.

**Decision: libmpv = prebuilt LGPL `mpv-dev-lgpl-x86_64` from zhongfly/mpv-winbuild (dynamic link, shipped
replaceable); binding = fallback, own thin FFI generated with `bindgen` over the ISC headers in `dvd-player`.**
Provisional for macOS (no LGPL source checked) and pending a load test of the DLL in phase 6 step 1.

## Spike F: track id mapping

Script: `spikes/spike_f_track_ids.py`. File with interleaved types (video, audio, subtitle, audio) so
per-type order and TrackNumber differ.

```
mkvinfo TrackNumber/type: 1 video, 2 audio, 3 subtitles, 4 audio
mpv track-list: video id=1 src-id=1 | audio id=1 src-id=2 | sub id=1 src-id=3 | audio id=2 src-id=4
```

Spike B file: 37th track has `src-id` 37 = its TrackNumber. (`ff-index` = TrackNumber − 1 here, but is an
ffmpeg stream index, not a Matroska field.)

**Decision: chosen = `track-list[].src-id` equals the Matroska TrackNumber (mpv's own mkv demuxer); map
manifest track numbers to `id` via `src-id` at load.** Per-type-order fallback not needed.

## Changes made from these decisions

- `docs/system-architecture.md`: open risks replaced by recorded decisions; licensing row and player
  track-id note updated.
- Phase 5: subtitle path, trailing silence padding, mux details (filename, concat-then-offset, cwd).
- Phase 6: stop mechanism, own FFI + LGPL DLL source, `src-id` mapping.
- Not edited (outside this task's scope): phase 4 `vobsub_writer.rs` is now required (it was conditional on
  spike C choosing it); phase 8 packaging should name the zhongfly LGPL archive as the Windows libmpv source.

## Unresolved questions

1. VLC frozen clock: video frames during the freeze were not observed (dummy vout; GUI check needed). Process
   timing shows playback continued. Padding fixes it regardless.
2. AC3 silence padding for copied AC3 tracks: same bitrate as the source or the lowest legal one? Bitrate
   change inside one AC3 track not tested in VLC/mpv.
3. Full padding (leading gaps too) vs. the trailing-only padding chosen here: leading gaps tested clean in both
   players; confirm on the first real packed disc.
4. LGPL libmpv for macOS: no source checked yet. Needed before phase 8.
5. zhongfly ffmpeg LGPLv3 claim relies on the README; consider a reproducible own build later for release.
6. Spikes A, C, D ran on synthetic H.264 / one real VobSub stream; rerun on the first real packed disc (phase 5 step 10).
