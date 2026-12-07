# Interactive Matroska format 1.1

Reference for files written by `dvd-packer-cli pack` and read by `dvd-player`. Source of truth:
`crates/dvd-core/src/manifest/` (types, `serde` names) and `crates/dvd-transcode/src/pack_record.rs`
(sector map). This page describes the shape and the rules a reader relies on.

## Recognising a file

- Global tag (no explicit TargetTypeValue, so Matroska's default 50) `DVD_INTERACTIVE_FORMAT` = `1.1`.
  `DVD_SOURCE_TITLE` names the disc (provider id, else the source folder name).
- Four attachments, by file name and MIME type:

| Name | MIME | Content |
|---|---|---|
| `manifest.json` | `application/json` | navigation, timeline, tracks, button sets (below) |
| `overlays.zip` | `application/zip` | stored (not deflated) PNGs named by content hash: button set base, select and action images |
| `ifo.zip` | `application/zip` | stored `VIDEO_TS.IFO` and every `VTS_nn_0.IFO`, byte-identical to the disc (`.BUP` when the IFO is unreadable) |
| `sector-map.json` | `application/json` | the pack record: enough, with `ifo.zip`, to rebuild `manifest.json` |

- Standard Matroska chapters exist for players without the VM: one per part of title (PTT), start at the
  first cell of the program, end at the end of its last cell. Parts of different titles that start at the
  same time (titles sharing cells) are one chapter named `Title 2, Chapter 2 / Title 3, Chapter 1`. The
  interactive player uses `titles[].ptt`, not the chapters.
- The player accepts any 1.x version. It checks the manifest against the file with the packer's validator
  (`crates/dvd-core/src/manifest/validate.rs`); if anything is wrong the file plays without menus.

## Keys

- Domain ids: `vmgm`, `vts<n>m` (title set `n` menus), `vts<n>t` (title set `n` titles); `fp` is the
  first-play PGC's domain.
- PGC keys: `fp`, `vmgm/lu<l>/pgc<p>`, `vts<n>m/lu<l>/pgc<p>` (language unit and PGC, 1-based),
  `vts<n>t/pgc<p>`.
- Timeline unit keys: `<domain>/v<VOB ID>c<Cell ID>`. First-play cells use `vmgm`. Every angle of an
  angle block is its own unit; PGCs that share cells share units.

## manifest.json

```json
{
  "format_version": "1.1",
  "timeline_unit": "seconds",
  "video": { "track": 1, "storage": [720, 480], "dar": "16:9", "standard": "NTSC" },
  "first_play_pgc": "fp",
  "timeline": { "vts2t/v1c1": { "start": 24.187, "end": 74.738 } },
  "tracks": { "vts2t": { "audio": { "0": 3 }, "subpicture": { "0": 4 } } },
  "domains": {
    "vts1m": { "wide": true, "menu_languages": ["en"],
               "overlay": { "source": [720, 480], "rect": [0, 0, 720, 480] } }
  },
  "titles": [ { "ttn": 1, "vts": 1, "vts_ttn": 1, "angles": 1, "ptt": [ { "pgc": "vts1t/pgc1", "pg": 1 } ] },
              { "ttn": 2, "vts": 2, "vts_ttn": 1, "angles": 1, "ptt": [], "skipped": true } ],
  "pgcs": { "vts1t/pgc1": { "number": 1, "domain": "vts1t", "entry": null, "programs": [1],
                            "audio_map": { "0": 0 }, "subpicture_map": {}, "palette": ["108080"],
                            "pre": [], "post": [], "cell_cmds": [],
                            "cells": [ { "ref": "vts1t/v1c1", "still_time": 0, "cmd": 0,
                                         "block_mode": "normal", "block_type": "none" } ],
                            "next": null, "prev": null, "goup": null, "still_time": 0, "uops": 0,
                            "parental_mask": 0, "playback_mode": "sequential" } },
  "button_sets": [ { "ref": "vts1m/v1c1", "from": 0.0, "to": 0.4, "base": "4a58bd5778af5c78.png",
                     "forced_select": 0, "forced_action": 0,
                     "buttons": [ { "id": 1, "rect": [100, 126, 120, 146], "auto_action": false,
                                    "nav": { "up": 9, "down": 2, "left": 9, "right": 2 },
                                    "select": "5936e3d94d8142bb.png", "action": "c814f362a6a73dc9.png",
                                    "cmd": { "raw": "200100000000000d", "op": "link" } } ] } ],
  "parental_masks": []
}
```

### Fields

- `timeline_unit`: `seconds` in a packed file (`sectors` only in navigation-only manifests from `trace`).
- `video`: Matroska track number of the single video track, output storage size, display aspect
  (`16:9` or `4:3`) and the disc's TV standard.
- `timeline[unit]`: measured `[start, end)` on the output, in seconds, whole milliseconds. Each `start` is
  a keyframe of the video track (checked by the packer). Units whose PGCs were all skipped are absent.
- `tracks[domain]`: Matroska track numbers read back from the written file, keyed by **physical**
  stream number (`audio`: AC3/DTS/LPCM/MPEG stream 0..7; `subpicture`: 0..31). Menu subpictures are
  rendered into `overlays.zip`, never muxed.
- `domains[domain]`: `wide` (IFO aspect), `menu_languages`, and `overlay`: where the domain's source
  frame (`source`, pixels) lands in the output frame (`rect` = `[x0, y0, x1, y1)`, exclusive end).
  Overlay PNGs keep source pixels; the player scales them into `rect`.
- `titles[ttn - 1]`: disc title table. `ptt[n - 1]` is chapter `n` as (PGC key, program number).
  `skipped: true` marks a title removed by the structure options; its number stays.
- `pgcs[key]`: the IFO program chain. `programs[p - 1]` is the 1-based cell index where program `p`
  starts. `audio_map`/`subpicture_map` map logical stream (SPRM 1/2) to physical stream; the subpicture
  entry has one stream per display mode (`4:3`, `wide`, `letterbox`, `panscan`). Commands keep `raw`
  (8 bytes hex) beside the decoded form.
- `button_sets[]`: buttons valid on cell `ref` during `[from, to)` seconds **relative to the cell
  start**. `rect` is `[x0, y0, x1, y1]` inclusive, already in **output** pixels. `base`, `select` and
  `action` name PNGs in `overlays.zip` (source pixels, mapped through `domains[d].overlay`). Button
  numbers and the number of buttons are at most 63 (SPRM 8 has six bits for them).

### How a player finds media

1. Cell `c` of PGC `k`: `timeline[pgcs[k].cells[c].ref]` gives the seconds to seek to and stop at.
2. Audio: logical stream `s` (SPRM 1) -> `pgcs[k].audio_map[s]` = physical `p` ->
   `tracks[pgcs[k].domain].audio[p]` = Matroska TrackNumber. Subpictures the same through
   `subpicture_map` and the display mode.
3. Video: `video.track`. mpv's `track-list[].src-id` equals the TrackNumber.
4. Overlays: PNG names from the button set, positions from `rect` (output pixels) or, for images,
   `domains[domain].overlay`.

## sector-map.json

```json
{
  "format_version": "1.1",
  "structure": { "skip_titles": [], "skip_pgcs": [], "first_play": null },
  "video": { "track": 1, "storage": [720, 480], "dar": "16:9", "standard": "NTSC" },
  "tracks": { "vts2t": { "audio": { "0": 3 }, "subpicture": { "0": 4 } } },
  "overlays": { "vts1m": { "source": [720, 480], "rect": [0, 0, 720, 480] } },
  "cells": {
    "vts2t/v1c1": { "domain": "vts2t", "vob": 1, "cell": 1, "segment": "vts2t-v1-c1..37",
                    "ranges": [[0, 30123]], "referenced": true, "angle": false,
                    "timeline": { "start": 24.187, "end": 74.738 }, "button_sets": [] }
  }
}
```

Each `cells` entry is the extraction's sector-map entry (domain, VOB ID, Cell ID, segment file stem,
inclusive `[first, last]` sector runs in the domain's VOB sector space, whether any PGC plays it,
whether it belongs to an angle block) plus the measured `timeline` range (`null` when the unit was not encoded) and the unit's button
sets as extracted (cell-relative seconds, source pixels).

**Rebuild.** Parse the IFOs from `ifo.zip`, build the navigation manifest, apply `structure`, then
finalise with the timeline, tracks, button sets, video and overlay placements from the record
(`dvd_transcode::rebuild_manifest`). The packer writes `manifest.json` through this same function,
so the rebuilt JSON is byte-identical (the packer checks this on every pack).

## Structure options

Recorded in `sector-map.json` `structure`:

- `skip_titles`: titles marked `skipped`; their PGCs (unless another kept title uses them) are removed.
- `skip_pgcs`: PGC keys removed (refused when a kept title's chapters use the PGC). Links to removed
  PGCs become `null`.
- `first_play`: the first-play PGC's commands are replaced by one jump: `{"kind": "title", "ttn": 1}`,
  `{"kind": "vmg_menu", "menu": 3}`, `{"kind": "vts_menu", "vts": 1, "menu": 3}` or
  `{"kind": "vmg_pgc", "pgcn": 2}` (`menu` is the PGC entry id: 2 title, 3 root, 4 subpicture,
  5 audio, 6 angle, 7 chapter).

Commands elsewhere on the disc that jump into removed titles or PGCs are kept as they are.
