# System Architecture: InterDVD

InterDVD is a Rust workspace with two desktop tools:

- **`dvd-packer`** converts a decrypted DVD-Video source (a `VIDEO_TS` folder or an ISO image) into one
  self-contained `.mkv`. The file holds transcoded video, every audio and subtitle stream, and the
  navigation data needed to replay the disc's menus.
- **`dvd-player`** is a libmpv-based player. For ordinary files it is a plain media player. When the
  interactive tag is present it activates the DVD virtual machine and draws menu overlays.

The same `.mkv` also plays as a plain, menu-first, disc-order video in VLC, mpv or Plex.

## 1. Scope

**Constraints**

- Rust; Windows, macOS and Linux; single output file.
- Own code is licensed Apache-2.0. No GPL crate is linked into either binary.
- ffmpeg is user-installed, auto-detected and run as a subprocess. It is never bundled.
- Native source resolution by default. Upscaling is an optional preset.

**Non-goals**

- Decryption (CSS or any other). Structure-protected discs get best-effort handling only.
- DVD-Audio, DVD-ROM extras, line-21 closed captions, karaoke extensions.
- Truly seamless mid-cell angle switching. Angle switching is a seek.
- Good fallback ordering. Menu-first disc order is accepted.
- UDF-only images without an ISO 9660 bridge. These fail with a clear error.

**Acceptance criteria**

1. Navigation trace parity: for each corpus disc, a scripted input sequence yields the same
   PGC, cell, button and register trace from our VM as from libdvdnav (dev-only oracle).
2. Every menu button on corpus discs is reachable, highlights correctly and lands on the same
   target as a reference player.
3. Cell stop is exact: no visible frame from a neighbouring timeline range at a cell end or still.
4. Multi-angle disc: angle selection plays the right angle; switching mid-cell lands at the same offset.
5. Output opens and plays from start to end in VLC and mpv with correct A/V sync.
6. `cargo deny check licenses` shows no GPL, AGPL or LGPL crate in either binary's dependency tree.

## 2. Licensing and dependencies

| Component | How used | Licence effect |
|---|---|---|
| Own crates | n/a | Apache-2.0 |
| ffmpeg (any build, including x265) | subprocess, user-installed | none (separate program) |
| libmpv | dynamic link, LGPL build (`-Dgpl=false`) | LGPL obligations: ship or allow replacement of the shared library |
| libmpv headers (`client.h`, `render.h`, `render_gl.h`) | own `bindgen` FFI in `dvd-mpv-sys` | ISC; keep the notice |
| libdvdnav and libdvdread | dev-only trace oracle, never shipped | none |
| Rust crates | linked | must be permissive; enforced by `cargo deny` (`deny.toml`) |

Common prebuilt Windows libmpv binaries are GPL builds. The Windows LGPL build is the prebuilt
`mpv-dev-lgpl-x86_64` archive from zhongfly/mpv-winbuild (built with `-Dgpl=false -Dcplayer=false`).
The `libmpv2` binding crate is LGPL-2.1, so it is not used; `dvd-mpv-sys` holds the bindgen output and loads
the shared library at run time (`libloading`), so the workspace builds without libmpv present.
`tools/fetch-libmpv.ps1` downloads the pinned archive (SHA-256 checked) into the git-ignored `third_party/libmpv/`.

## 3. Workspace

| Crate | Kind | Role |
|---|---|---|
| `dvd-core` | library | Manifest types (`serde`), VM decoder and interpreter |
| `dvd-parser` | library | Source reader (folder, ISO 9660), IFO parser, NAV pack parser, VOB cell extractor |
| `dvd-spu` | library | Subpicture RLE decode, palette and contrast, button crops to PNG |
| `dvd-transcode` | library | ffmpeg discovery, per-segment encode, PTS measurement, final mux |
| `dvd-packer-cli` | binary | Headless packer; also `inspect` and `trace` subcommands |
| `dvd-packer-gui` | binary | `eframe`/`egui` and `rfd`; HandBrake-style layout |
| `dvd-mpv-sys` | library | libmpv FFI (bindgen output, run-time loading); the only crate with `unsafe` |
| `dvd-player` | binary | `eframe` (glow backend), `egui` and libmpv |
| `tools/oracle` | dev-only | libdvdnav trace harness; not a workspace member, excluded from release builds |

Packer GUI extras: ISO as input, ffmpeg path field with auto-detect status, optional upscale preset,
angle listing in the structure inspector.

Conventions: files under about 200 lines; snake_case Rust modules with descriptive names;
`thiserror` for library errors; `anyhow` only in binaries; no `unsafe` outside `dvd-mpv-sys`.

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
        |                 - one program stream per contiguous VOB run;
        |                   each angle cell of an interleaved block routed by the
        |                   VOB ID and Cell ID found in its NAV packs
        |
 [4] SPU renderer       menu subpictures -> base / select / action PNGs per button set
        |
 [5] Encode             ffmpeg per segment (video), keyframe forced at each cell start
        |               audio: copy (AC3/DTS), PCM -> FLAC, or re-encode
        |
 [6] Measure            real PTS of each cell start and end -> timeline table
        |
 [7] Manifest build     VM AST + raw hex, PGCs, button sets, track map, timeline
        |
 [8] Mux                ffmpeg: video + per-(domain, stream) audio and subtitle tracks
                        with offsets, chapters, global tags, attachments
```

Notes

- Title VOBs (`VTS_xx_1..9.VOB`) form one logical sector space. Sector addresses in the IFO are relative to it.
- A segment is a contiguous run of cells sharing a VOB ID. Audio is cut only at segment boundaries,
  never per cell, to avoid AC3 frame drift.
- Mixed frame rates (film titles, video menus) are stored as variable-frame-rate timestamps in Matroska.
- Mixed aspect ratios: pad only when the disc mixes 4:3 and 16:9. Button rectangles are transformed at pack
  time; overlay PNGs keep source pixels and each domain records where its frame lands (`domains[d].overlay`).
- Segments encode independently, so encoding is parallelisable and resumable.
- Menu subpicture streams are rendered to PNG and are not muxed as subtitle tracks. Title subpictures stay VobSub.
- Timeline unit: a unique (domain, VOB ID, Cell ID) entry. Each angle of a multi-angle block has its own
  VOB ID and Cell ID, so it is its own timeline unit. PGCs that share cells share timeline entries.
- Cell timing comes from measured PTS of encoded segments, not from summed IFO frame counts. IFO
  timing is approximate; telecine and deinterlacing change frame counts.

### Implementation decisions from the risk spikes

Settled by throwaway spikes on synthetic media (evidence: `plans/reports/spike-results-261206.md`).

- **Exact cell stop:** the player sets mpv's `end` property at runtime with `keep-open=yes`; mpv pauses
  on the last frame before `end` (50/50 frame-exact). A-B loop jumps back instead of holding; polling
  `time-pos` is racy. No freeze padding.
- **Final mux:** one ffmpeg call (38 inputs tested) with per-input `-itsoffset`, chapters and global tags
  from an ffmetadata input, and `-attach` with explicit `mimetype` and `filename`. A track built from several
  segment pieces is concatenated (stream copy) first, then placed with one offset. ffmpeg runs with the
  work dir as cwd and short relative paths (Windows command-line limit). Global tags are written without an
  explicit TargetTypeValue, which means 50 by the Matroska default.
- **VobSub palette:** a stream copy of `dvd_subtitle` writes no CodecPrivate, so players use a default
  palette. The packer writes an `.idx` (PGC palette, timestamps, file positions) next to the `.sub`
  (subpicture packets as a program stream) and ffmpeg muxes the pair; mpv and VLC use that palette.
- **Sparse tracks:** gaps before a track's data are clean in mpv and VLC. When a selected track's data ends
  before the file does, VLC's clock freezes until the next seek. Every audio track is therefore padded with
  silence (same codec and layout, lowest accepted bitrate) from the end of its data to the end of the
  timeline. The same silence also fills gaps between two pieces of one track (other domains' segments in
  between), because a track is one concatenated file; only the gap before the first piece stays empty.
- **libmpv licensing:** see section 2. The render API offers only OpenGL and software types.
- **Track id mapping:** under mpv's own Matroska demuxer `track-list[].src-id` equals the TrackNumber. Under
  the libavformat demuxer `src-id` is 0 and `ff-index` is the TrackEntry position, so the player also reads
  the TrackNumbers in entry order from the file and maps through either, again whenever the list changes.
- **Synthetic media vs. real discs:** spikes A, C and D were rerun on the first real packed disc (results in
  `plans/reports/spike-rerun-real-pack-261207.md`).

## 5. Container layout

- **Video:** one AV1 or HEVC track in disc order: VMGM menus, then per VTS its menus and titles.
- **Audio and subtitles:** one track per (domain, physical stream). Language and channel flags come from IFO attributes.
- **Chapters:** standard Matroska chapters for each title's PTT entries, for fallback players. Entries of
  different titles with the same start (titles sharing cells) become one chapter carrying all their names,
  because ffmpeg's muxer keeps only the first of equal starts.
- **Global tags (TargetTypeValue 50):** `DVD_INTERACTIVE_FORMAT = 1.1`, `DVD_SOURCE_TITLE`.
- **Attachments:**
  1. `manifest.json` (`application/json`)
  2. `overlays.zip` (`application/zip`, stored, not deflated)
  3. `ifo.zip`: the original `VIDEO_TS.IFO` and `VTS_xx_0.IFO` files, untouched
  4. `sector-map.json`: (domain, VOB ID, Cell ID) -> sector range, measured timeline range and extracted
     button sets, plus the structure options, read-back track numbers, video track and frame placements

Attachments 3 and 4 make the manifest a derived view. A later packer or player version can rebuild it; the
packer itself writes the manifest through that rebuild path and checks the result on every pack. Full
reference: [manifest-format.md](manifest-format.md).

## 6. Manifest schema

The manifest is `manifest.json`. Sketch:

```json
{
  "format_version": "1.1",
  "video": { "track": 1, "storage": [720, 480], "dar": "16:9", "standard": "NTSC" },
  "first_play_pgc": "fp",

  "timeline": {
    "vts1t/v1c1": { "start": 95.262, "end": 409.004 },
    "vts1t/v3c1": { "start": 2210.1, "end": 2301.5 },
    "vts1t/v3c2": { "start": 2301.5, "end": 2392.9 }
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
        { "ref": "vts1t/v1c1", "still_time": 0, "cmd": 0, "block_mode": "normal", "block_type": "none" },
        { "ref": "vts1t/v3c1", "still_time": 0, "cmd": 0, "block_mode": "first", "block_type": "angle" },
        { "ref": "vts1t/v3c2", "still_time": 0, "cmd": 0, "block_mode": "last", "block_type": "angle" }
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

Rules for the model

- **Cells and angle blocks.** A PGC cell is a reference to one timeline unit (`ref`). A multi-angle block is
  modelled as consecutive cells in the PGC, each with its own VOB ID and Cell ID and its own timeline entry.
  `block_mode` is `normal`, `first`, `in_block` or `last`; `block_type` is `none` or `angle`. The angle number
  of a cell is its position within its block. No separate `angles` array exists on the timeline.
- **Timeline** is keyed by the timeline unit reference (`domain/v<VOB ID>c<Cell ID>`) and holds the measured start and end.
- **VM commands** keep `raw` (8 bytes of hex) beside the decoded form. The player executes the decoded form and can re-decode from `raw`.
- **Conditions** are structured, never strings: `{ "cmp": "eq", "lhs": {"gprm": 1}, "rhs": {"imm": 1} }`.
- **Coverage.** The VM must cover: Set (all operations, GPRM counter mode); SetSystem (STN, NVTMR, HL_BTNN,
  AMXMD, GPRMMD); Link and all Link sub-instructions; Jump and Call (JumpTT, JumpVTS_TT, JumpVTS_PTT,
  JumpSS, CallSS with resume cell); Goto, Break and Exit; compound compare-set-link forms; RSM state;
  parental blocks; random and shuffle PGCs; navigation timer; UOPs.
- **Chapters** are PTT entries mapped to (PGC, program) and then to the first cell of the program. They are
  not cell indices.
- **Button sets** are time-ranged (`from`, `to`) following the PCI validity window, because PCI changes mid-cell
  and buttons also exist in titles.

## 7. Player

**Stack**

- `eframe` (glow backend) and `egui`. eframe owns the window and GL context; mpv renders through the libmpv
  render API into the default framebuffer from an egui paint callback, using eframe's GL function
  resolver. The base subpicture, button highlights and HUD are egui textures and widgets painted after
  it in the same frame. (Raw `glutin`/`glow` would need `unsafe` in the player crate.)
- Tag detection and attachment loading through a small own EBML reader (top-level elements before the
  first cluster plus SeekHead targets; the payload is never read). Overlays come from `overlays.zip`
  through an own reader for stored entries (by exact name, CRC-checked). Size caps bound the manifest,
  the archive and decoded pixels. Everything is held in RAM.
- The `dvd-core` VM is shared with the packer.

**Runtime loop**

1. Tag present: load manifest and overlays. Initialise GPRM 0..15 to 0 and SPRM to defaults.
2. Run the first-play PGC pre-commands.
3. Enter a PGC cell: seek exactly to the cell's timeline range, then select tracks from `tracks[domain]` and
   the PGC maps (a track switch before the seek makes mpv's refresh seek collide with it: video decodes
   from the wrong place until the next keyframe). The angle comes from SPRM 3.
4. During playback: activate button sets whose `[from, to)` covers the clock. Hover and arrow keys change
   selection; click or Enter runs the button command.
5. Cell end: still (N seconds or infinite), cell command, then next cell. After the last cell: PGC still,
   post-commands, then the `next` link.

**Points that need care**

- **Exact cell stop:** runtime `end` property with `keep-open=yes` (section 4 decisions).
- **Non-adjacent cells:** a PGC whose cells are not contiguous on the timeline costs a seek between them. Accepted for v1.
- **Angle switch:** seek to the same offset inside the other angle's timeline range.
- **Track ids:** resolved from `track-list` (section 4) whenever mpv updates it.
- **Play-through:** when the VM goes straight to the cell that follows on the timeline, mpv's `end` moves to
  that cell's stop and the cell end is the time reaching the next cell's first frame (no seek, no gap).
- **Early video end:** menu cells often hold one video frame for the whole cell and have no audio, so mpv
  reaches `end` right after showing it. The player holds that frame for the rest of the cell's duration
  before the cell ends. `eof-reached` only counts after the cell's seek has completed.
- **mpv pause:** `keep-open-pause=no`; holding the frame at `end` never changes `pause`, which only the
  player and the user set.
- **Scrubbing** is locked while a button set is active or while the PGC prohibits it (UOPs).
- **Still menus:** hold the last frame; keep overlay and input live; menu audio loops by seeking.

**UX:** chromeless window; floating translucent on-screen controls with Root Menu, Title Menu, chapter,
audio and subtitle controls; remote-style keys. Background blur behind the controls is a custom shader in the GL pass.

## 8. Known limits

- Linux builds are produced and packaged but not verified. Windows and macOS are the verified platforms.
- Multi-angle and multi-VTS corpus discs are needed to verify acceptance criteria 4 and the per-domain
  audio mapping. Until then those paths are unverified.
- The synthetic-media spikes do not prove behaviour on real discs. Spike checks are repeated on the first real packed disc.
- `iDVD` is an Apple trademark; the public name is InterDVD.
