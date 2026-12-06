# Technical Design v1.1: Interactive DVD-to-MKV Suite

**Status:** brainstorm outcome, supersedes draft `interactive_dvd_to_mkv_suite_technical_design.md` (v1.0)
**Date:** 2026-12-06
**Language:** Rust workspace | **Platforms:** Windows, macOS, Linux
**License:** dual MIT / Apache-2.0 (own code)

Items marked **[verify]** come from domain knowledge and were not checked against current docs; confirm during planning or prototyping.

---

## 1. Delivery contract

**Outcome**
- `dvd-packer`: converts a decrypted DVD-Video source (`VIDEO_TS` folder or ISO image) into one self-contained `.mkv` holding transcoded video, all audio/subtitle streams, and full navigation data.
- `dvd-player`: libmpv-based player. Plain media player for ordinary files; activates DVD VM + menu overlay when the interactive tag is present.
- The same `.mkv` plays as a plain (menu-first, disc-order) video in VLC / mpv / Plex.

**Constraints**
- Rust; three desktop OSes; single output file.
- Own code permissively licensed: no GPL library linked into either binary.
- ffmpeg is user-installed, auto-detected, invoked as a subprocess. Not bundled.
- Native source resolution by default; upscale is an optional preset.

**Non-goals**
- CSS or any other decryption; structure-protected discs (ARccOS-style fake cells) get best effort only.
- DVD-Audio, DVD-ROM extras, line-21 closed captions, karaoke extensions.
- Truly seamless mid-cell angle switching (v1 does a seek).
- Good fallback ordering: menu-first disc order is accepted.
- UDF-only images without an ISO 9660 bridge (fail with a clear error).

**Acceptance criteria**
1. Navigation trace parity: for each corpus disc, a scripted input sequence yields the same PGC/cell/button/register trace from our VM as from libdvdnav (dev-only oracle).
2. Every menu button on corpus discs is reachable, highlights correctly, and lands on the same target as a reference player.
3. Cell stop is exact: no visible frame from a neighbouring timeline range at a cell end or still.
4. Multi-angle disc: angle selection plays the right angle; switching mid-cell lands at the same offset.
5. Output opens and plays start to end in VLC and mpv with correct A/V sync.
6. `cargo deny` (or equivalent) shows no GPL crate in either binary's dependency tree.

---

## 2. Changes from v1.0

| Area | v1.0 | v1.1 | Why |
|---|---|---|---|
| DVD parsing | `libdvdread` FFI, static | pure-Rust ISO 9660 + IFO + NAV parser | GPL; also needed for own VOB walking |
| VOB reading | ffmpeg reads VOBs | Rust extractor cuts cells by sector range | shared cells, angles, exact boundaries |
| Timeline unit | per PGC cell | unique (domain, VOB ID, Cell ID), per angle | PGCs share cells |
| Cell timing | sum of IFO frame counts | measured PTS of encoded segments | IFO time is approximate; telecine/deinterlace change counts |
| Stream map | one global map | per-PGC logical-to-track map; one MKV track per (domain, stream) | each VTS/menu has its own stream set |
| Buttons | one group per cell | time-ranged button sets (per PCI validity window) | PCI changes mid-cell; buttons exist in titles too |
| VM storage | JSON AST only | structured AST + raw 8-byte hex per command + raw IFOs attached | transpiler bugs fixable without re-rip |
| Muxing | `mkvmerge` | ffmpeg only | one dependency fewer |
| Highlight drawing | mpv `osd-overlay` | own GL textures in the player's render pass | `osd-overlay` is ASS-only **[verify]** |
| Video backend | Vulkan/D3D11/Metal FBO | OpenGL via libmpv render API | render API is OpenGL/software only **[verify]** |
| Track switching | `set aid <track_uid>` | map Matroska track number to mpv track id at load | mpv ids are not UIDs |
| Canvas | 1920x1080 | source storage resolution + DAR | no baked upscale |
| ffmpeg / mkvmerge | bundled | ffmpeg user-installed; mkvmerge dropped | user decision; licence |
| Roadmap | parser, transcode, GUI, player | CLI + VM + oracle first; GUIs last | risk is in VM, timeline, stop precision |

Unchanged: single file, single sequential video track, menu-first disc order, `manifest.json` + `overlays.zip` attachments, egui packer GUI, IINA-style player UX.

---

## 3. Licensing and dependencies

| Component | How used | Licence effect |
|---|---|---|
| Own crates | n/a | MIT OR Apache-2.0 |
| ffmpeg (any build, incl. x265) | subprocess, user-installed | none (separate program) |
| libmpv | dynamic link, **LGPL build** (`-Dgpl=false`) | LGPL obligations only: ship/replaceable shared lib |
| libdvdnav + libdvdread | dev-only trace oracle, never shipped | none |
| Rust crates | linked | must be permissive; enforce with `cargo deny` |

Risks: common prebuilt Windows libmpv binaries are GPL builds, so an LGPL build must be produced or sourced. Check whether the LGPL build drops anything the player needs **[verify]**.

---

## 4. Packer pipeline

```text
VIDEO_TS folder | ISO image
        |
 [1] Source reader      pure Rust: directory, or ISO 9660 bridge -> file extents
        |
 [2] IFO parser         VMGI + VTSI: TT_SRPT, PGCI, PGCI_UT (menus), PTT_SRPT,
        |               C_ADT (cell address table), VOBU_ADMAP, stream attributes
        |
 [3] VOB walker         per domain, per unique (VOB ID, Cell ID):
        |                 - sector ranges from C_ADT
        |                 - NAV packs: PCI (buttons, highlight palette, validity PTS)
        |                              DSI (ILVU / angle info, VOBU PTS)
        |                 - writes one program stream per contiguous VOB run,
        |                   one per angle for interleaved blocks
        |
 [4] SPU renderer       menu subpictures -> base / select / action PNGs per button set
        |
 [5] Encode             ffmpeg per segment (video), keyframe forced at each cell start
        |               audio: copy (AC3/DTS), PCM -> FLAC, or re-encode
        |
 [6] Measure            real PTS of each cell start/end -> timeline table
        |
 [7] Manifest build     VM AST + raw hex, PGCs, button sets, track map, timeline
        |
 [8] Mux                ffmpeg: video + per-(domain,stream) audio/sub tracks with
                        offsets + chapters + global tags + attachments
```

Notes
- Title VOBs (`VTS_xx_1..9.VOB`) are one logical sector space; sector addresses in the IFO are relative to it.
- Segment = contiguous run of cells sharing a VOB ID (and angle). Audio is cut only at segment boundaries, never per cell, to avoid AC3 frame drift.
- Mixed frame rates (film titles, video menus) are stored as VFR timestamps in Matroska.
- Mixed aspect ratios: pad only when the disc mixes 4:3 and 16:9; button rects are transformed at pack time.
- Segments encode independently, so encoding is parallelisable and resumable.
- Menu subpicture streams are rendered to PNGs and not muxed as subtitle tracks. Title subpictures stay VobSub.

Open implementation risks (prototype early)
- **Final mux:** many inputs with per-input time offsets may be unwieldy in one ffmpeg call. Fallback: small pure-Rust Matroska muxer.
- **VobSub palette:** the palette lives in the PGC, not the stream; it must reach the MKV CodecPrivate or colours are wrong **[verify how ffmpeg handles this]**.
- **Sparse tracks:** audio tracks exist only inside their own domain's time ranges; confirm mpv and VLC seek cleanly across the gaps.

---

## 5. Container layout

- **Video:** one AV1 or HEVC track, disc order (VMGM menus, then per VTS: menus, titles).
- **Audio / subtitles:** one track per (domain, physical stream). Language and channel flags from IFO attributes.
- **Chapters:** standard Matroska chapters for each title's PTT entries (fallback players).
- **Global tags (TargetTypeValue 50):** `DVD_INTERACTIVE_FORMAT = 1.1`, `DVD_SOURCE_TITLE`.
- **Attachments:**
  1. `manifest.json` (`application/json`)
  2. `overlays.zip` (`application/zip`, stored not deflated)
  3. `ifo.zip`: original `VIDEO_TS.IFO` and `VTS_xx_0.IFO` files, untouched
  4. `sector-map.json`: (domain, VOB ID, Cell ID, angle) -> sector range and timeline range

Attachments 3 and 4 make the manifest a derived view: a later packer or player version can rebuild it.

---

## 6. Manifest schema (sketch)

```json
{
  "format_version": "1.1",
  "video": { "storage": [720, 480], "dar": "16:9", "standard": "NTSC" },
  "first_play_pgc": "fp",

  "timeline": {
    "vts1t/v1c1": { "start": 95.262, "end": 409.004 },
    "vts1t/v3c2": { "angles": [ { "start": 2210.1, "end": 2301.5 },
                                { "start": 2301.5, "end": 2392.9 } ] }
  },

  "tracks": {
    "vts1t": { "audio": { "0": 2, "1": 3 }, "subpicture": { "0": 7 } },
    "vts1m": { "audio": { "0": 1 } }
  },

  "titles": [ { "ttn": 1, "vts": 1, "vts_ttn": 1, "angles": 2,
                "ptt": [ { "pgc": "vts1t/pgc1", "pg": 1 } ] } ],

  "pgcs": {
    "vts1t/pgc1": {
      "domain": "vts1t",
      "playback_mode": "sequential",
      "next": null, "prev": null, "goup": null,
      "still_time": 0,
      "uops": 0,
      "audio_map": { "0": 0, "1": 1 },
      "subpicture_map": { "0": { "4:3": 0, "wide": 0, "letterbox": 0, "panscan": 0 } },
      "palette": ["108080", "eb8080"],
      "programs": [1, 3],
      "pre": [ { "raw": "3002000000010000", "op": "jump", "kind": "link_pgcn", "pgcn": 2 } ],
      "post": [],
      "cell_cmds": [],
      "cells": [
        { "ref": "vts1t/v1c1", "still_time": 0, "cmd": 0, "block": null },
        { "ref": "vts1t/v3c2", "still_time": 0, "cmd": 0, "block": "angle" }
      ]
    }
  },

  "button_sets": [
    { "ref": "vts1m/v1c1", "from": 0.0, "to": 28.4,
      "base": "bs0001_base.png",
      "forced_select": 1, "forced_action": 0,
      "buttons": [
        { "id": 1, "rect": [140, 228, 260, 256], "auto_action": false,
          "nav": { "up": 3, "down": 2, "left": 1, "right": 1 },
          "select": "bs0001_b01_sel.png", "action": "bs0001_b01_act.png",
          "cmd": { "raw": "3003000000010001", "op": "jump", "kind": "jump_vts_tt", "ttn": 1 } }
      ] }
  ]
}
```

VM representation rules
- Every command keeps `raw` (8 bytes hex) beside the decoded form; the player executes the decoded form and can re-decode from `raw`.
- Conditions are structured: `{ "cmp": "eq", "lhs": {"gprm": 1}, "rhs": {"imm": 1} }`, never strings.
- Must cover: Set (all ops, GPRM counter mode), SetSystem (STN, NVTMR, HL_BTNN, AMXMD, GPRMMD), Link + all Link sub-instructions, Jump/Call (JumpTT, JumpVTS_TT, JumpVTS_PTT, JumpSS, CallSS with resume cell), Goto/Break/Exit, compound compare-set-link forms, RSM state, parental blocks, random/shuffle PGCs, nav timer, UOPs.
- Chapter = PTT -> (PGC, program) -> first cell of the program. Not a cell index.

---

## 7. Player

**Stack**
- `winit` + `egui`; video through the libmpv render API on OpenGL; HUD, base subpicture and button highlights drawn as textures in the same GL pass.
- Tag detection + attachment load via a permissive Matroska/EBML crate; `zip` crate for overlays, all in RAM.
- `dvd-core` VM shared with the packer.

**Runtime loop** (unchanged in shape from v1.0)
1. Tag present -> load manifest and overlays; init GPRM 0..15 = 0, SPRM defaults.
2. Run first-play PGC pre-commands.
3. Enter PGC/cell: select tracks from `tracks[domain]` + PGC maps; seek to the cell's timeline range (angle from SPRM 3).
4. During playback: activate button sets whose `[from, to)` covers the clock; hover/arrow keys change selection; click/Enter runs the button command.
5. Cell end: cell still (N seconds or infinite), cell command, next cell; after the last cell: PGC still, post-commands, `next` link.

**Points that need care**
- **Exact cell stop:** polling `time-pos` overshoots. Prototype an mpv-enforced stop (`end` / A-B loop / `keep-open`) before building anything on top **[verify which is frame-exact and runtime-settable]**.
- **Non-adjacent cells:** a PGC whose cells are not contiguous on the timeline costs a seek between them; accepted for v1.
- **Angle switch:** seek to the same offset inside the other angle's range.
- **Track ids:** resolve Matroska track number -> mpv `aid`/`sid` once from `track-list` at load **[verify the property that exposes the container track number]**.
- **Scrubbing** is locked while a button set is active or the PGC prohibits it (UOPs).
- **Still menus:** hold the last frame, keep overlay and input live; menu audio loops by seek.

**UX** as in v1.0 §6.1 (chromeless window, floating translucent OSC with Root Menu / Title Menu / chapter / audio / subtitle controls, remote-style keys). Background blur behind the OSC is a custom shader in the GL pass.

---

## 8. Workspace

| Crate | Role |
|---|---|
| `dvd-core` | manifest types (`serde`), VM decoder + interpreter |
| `dvd-parser` | source reader (folder, ISO 9660), IFO parser, NAV pack parser, VOB cell extractor |
| `dvd-spu` | subpicture RLE decode, palette/contrast, button crops -> PNG |
| `dvd-transcode` | ffmpeg discovery, per-segment encode, PTS measurement, final mux |
| `dvd-packer-cli` | headless packer; also `inspect` and `trace` subcommands |
| `dvd-packer-gui` | `eframe`/`egui` + `rfd`, HandBrake-style layout from v1.0 §5.3 |
| `dvd-player` | winit + egui + libmpv |
| `xtask` / `tools/oracle` | dev-only libdvdnav trace harness, excluded from release builds |

Packer GUI additions over v1.0: ISO as input, ffmpeg path field with auto-detect status, optional upscale preset, angle listing in the structure inspector.

---

## 9. Roadmap

1. **Parser + VM (CLI):** workspace, source reader, IFO parser, VM decoder/interpreter, `inspect` and `trace` commands, libdvdnav oracle, trace parity on the corpus.
2. **Extraction + SPU:** VOB walker, angle demux, NAV/PCI button sets, PNG rendering.
3. **Encode + mux:** per-segment encode, PTS measurement, manifest build, ffmpeg mux; verify fallback playback in VLC/mpv.
4. **Player core:** minimal window, libmpv GL, exact-stop prototype, VM runtime, overlays, input. No polish.
5. **Packer GUI.**
6. **Player polish:** OSC, gestures, plain-file mode, packaging with LGPL libmpv.

Phase 4's exact-stop prototype and phase 3's mux/palette checks can be spiked during phase 1, since they could change the container design.

---

## 10. Unresolved questions

1. Project name: "iDVD" is an Apple trademark; pick a different public name before any release.
2. Does the corpus include a multi-angle disc, an animated-menu disc, and a multi-VTS disc with differing audio sets? Missing types need sourcing for acceptance criteria 1-4.
3. Minimum ffmpeg version to require (depends on encoder and muxing features confirmed in the spikes).
4. Prior art worth a look before freezing the manifest: Matroska's DVD-menu chapter codec (`ChapProcessCodecID=1`) and `B_VOBBTN` button track **[verify current spec status]**. Recommendation stands: custom manifest, since both ends are ours.
