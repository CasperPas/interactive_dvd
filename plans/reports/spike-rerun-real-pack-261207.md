# Spikes A, C, D rerun on a real pack (2026-12-07)

File: corpus disc (16 titles, 2 VTS) packed with `--preset fast-hevc-hardware` (hevc_nvenc, CQ 24,
bwdif): 1068.5 MB, 6422.145 s, 49 cells, 38 chapters, 2 audio + 1 VobSub track. Scripts and outputs in
scratch (not kept): `spike_rerun.py` (reuses `spikes/mpv_ipc.py`, `spikes/spike_d_sparse_vlc.py`),
`vlc_playback_check.py`. mpv 0.42.0, VLC 3.0.24.

## A: exact cell stop (mpv `end` property, keep-open)

30 random cells (menus and feature), seek to `max(start, end - 1.5 s)`, play until mpv pauses,
compare `time-pos` with the last video packet time before the cell end (ffprobe).

| `end` value | exact | misses |
|---|---|---|
| cell end as written in the manifest | 19/30 | 11 × one frame late (+33/+34 ms: the next cell's first frame) |
| cell end − 0.5 ms | 30/30 | none |

Cause: timeline values are whole milliseconds and the next cell's first frame has exactly that
timestamp; after float conversion mpv sometimes sees that frame as before `end`. **Player rule
(phase 6): set `end` to the cell end minus half a millisecond** (any margin below half a frame
works). Mechanism decision unchanged.

## C: VobSub palette

- `mkvextract` of the subtitle track: CodecPrivate `palette:` line equals the packed `.idx` palette
  (PGC palette of the title PGC). Tool-checked.
- mpv screenshot with subtitles at 3221.3 s: white text in a black box (palette entries 3 and 1), as
  on the disc. Judged by eye; no reference render compared. VLC subtitle rendering not checked.

## D: sparse audio tracks in VLC

rc-interface clock trace (whole seconds, every ~0.8 s):

- `vts1t` track (data 4.067-23.72 s, padded with AC3 silence to 6422 s), play 21 → 28 s across its
  data end: clock advances `[20, 21, 21, 22, 23, 24, 25]`. No freeze.
- `vts2t` track (data from 24.187 s), start at 21 s in its leading gap, play across the data start:
  `[22, 23, 24, 25, 25, 26, 27, 28, 29]`. No freeze.
- `vts1t` track, start at 84 s inside its padded tail: `[84, 85, 86, 87, 87]`.

Log noise as in the original spike ("too low audio sample frequency (0)", "failed to create audio
output") appears in all runs. Padding cost: 6398.4 s of 32 kbit/s AC3 silence = 27.0 MB (2.5 % of
the file). Interior gaps between pieces of one track are padded the same way; this disc has none.

## Playback (acceptance)

- mpv: whole file decoded start to end (`--untimed`, video + audio + subtitles), see backlog entry.
- VLC: length 6422 s, 38 chapters listed, `chapter_n` jumps 0 → 25 s → 75 s (chapter starts
  24.187, 74.738), start plays, seek to 6412 s plays to the end and VLC exits by itself. The middle
  of the file was not played in real time in VLC.
- A/V offset at segment joins: ffprobe first audio packet vs segment offset on the output, 0.0 ms at
  both joins that carry audio (`vts1t` at 4.067 s, `vts2t` at 24.187 s); on the disc both segments'
  audio starts at their first video frame. Tool-measured. Lip sync inside the feature was not
  checked by eye or ear (each title is one segment, so it is the source's own A/V alignment copied).
