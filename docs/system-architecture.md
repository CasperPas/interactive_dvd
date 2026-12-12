# System Architecture: InterDVD

InterDVD is a Rust workspace with two desktop tools:

- **`dvd-packer`** converts a decrypted DVD-Video source (a `VIDEO_TS` folder or an ISO/NRG image) into one
  self-contained `.mkv`. The file holds transcoded video, every audio and subtitle stream, and the
  navigation data needed to replay the disc's menus.
- **`dvd-player`** is a libmpv-based player. For ordinary files it is a plain media player. When the
  interactive tag is present it activates the DVD virtual machine and draws menu overlays.

The same `.mkv` also plays as a plain, menu-first, disc-order video in VLC, mpv or Plex.

## 1. Scope

**Constraints**

- Rust; Windows, macOS and Linux; single output file.
- Own code is licensed Apache-2.0. No GPL crate is linked into either binary.
- ffmpeg is run as a subprocess, never linked. The Windows packages bundle FFmpeg 9.1 (LGPL 2.1 or later, built without
  `--enable-gpl`, `--enable-nonfree` or `--enable-version3`) as a replaceable program. The lookup order is the
  ffmpeg the user chose, the bundled copy, then `PATH`.
- Native source resolution by default. Upscaling is an optional preset.

**Non-goals**

- Decryption (CSS or any other). Structure-protected discs get best-effort handling only.
- DVD-Audio, DVD-ROM extras, line-21 closed captions, karaoke extensions.
- Truly seamless mid-cell angle switching. Angle switching is a seek.
- Good fallback ordering. Menu-first disc order is accepted.
- UDF-only images without an ISO 9660 bridge (also inside an NRG image), and track-at-once (TAO)
  NRG images. These fail with a clear error. Disc-at-once NRG images are unwrapped to their data
  track and read like ISO images. Positive NRG coverage is synthetic images in every supported
  sector layout, plus an NRG written from the published layout around a real DVD-Video disc
  (inspect/extract byte-identical to the folder and ISO forms, pack validates end to end);
  real Nero CD images were verified to reach the ISO layer (or the TAO rejection). A
  Nero-authored DVD-Video NRG image has not been tested.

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
| FFmpeg 9.1 (bundled in the packages) | subprocess; a separate, replaceable program | LGPL 2.1 or later: licence texts, source archive and replacement kept with the package |
| ffmpeg chosen by the user (any build, including x264/x265) | subprocess | none (separate program) |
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
| `dvd-parser` | library | Source reader (folder, ISO 9660, Nero NRG), IFO parser, NAV pack parser, VOB cell extractor |
| `dvd-spu` | library | Subpicture RLE decode, palette and contrast, button crops to PNG |
| `dvd-transcode` | library | ffmpeg discovery, per-segment encode, PTS measurement, final mux |
| `dvd-packer-cli` | binary | Headless packer; also `inspect` and `trace` subcommands |
| `dvd-packer-gui` | binary | `eframe`/`egui` and `rfd`; HandBrake-style layout |
| `dvd-mpv-sys` | library | libmpv FFI (bindgen output, run-time loading) and the GL backdrop-blur pass; the only crate with `unsafe` |
| `dvd-ui-theme` | library | Shared look of both windows: colours, spacing, radii, type scale, motion, egui style ([design guidelines](design-guidelines.md)) |
| `dvd-player` | binary | `eframe` (glow backend), `egui` and libmpv |
| `tools/oracle` | dev-only | libdvdnav trace harness; not a workspace member, excluded from release builds |

Packer GUI extras: ISO/NRG as input, ffmpeg path field with auto-detect status, optional upscale preset,
angle listing in the structure inspector.

Conventions: files under about 200 lines; snake_case Rust modules with descriptive names;
`thiserror` for library errors; `anyhow` only in binaries; no `unsafe` outside `dvd-mpv-sys`.

## 4. Packer pipeline

```text
VIDEO_TS folder | ISO/NRG image
        |
 [1] Source reader      pure Rust: directory, ISO 9660 bridge, or NRG data track -> file extents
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
- Segments encode independently, so encoding is parallelisable and resumable. A work directory is bound
  to its disc by `source.json` (hash of the IFO files, VOB names and sizes); a different disc, or a
  non-empty folder without that record, is refused, never wiped. An encode is reused only when its
  settings, the disc and the segment's sector ranges all match. The first failed encode cancels the
  others still running. The CLI default work directory is `<output>.work`, as in the GUI.
  A pack that passes its read-back checks removes that directory
  (the packer's own subfolders and files; anything else put beside them stays); a directory given with `--work` is kept.
- Encoders are found per machine: each candidate gets a test encode (8-bit and 10-bit, time-limited and
  cancel-aware), and only the ones that pass are offered. Advanced encoder options are a checked list
  (`encoder_option_table`); they become ffmpeg arguments. Extra ffmpeg options must be listed by ffmpeg for the
  encoder and pass the name rules (`extra_option_refusals`); a dictionary option (`svtav1-params`, `x265-params`,
  `x264-params`) takes only the keys in `encoder_param_allow_list`, and every other dictionary is refused.
  Settings with no advanced options fingerprint as before.
- The ffmpeg binary and its version are not part of the encode fingerprint, so a finished encode made by one
  ffmpeg is reused by another when the settings, disc and sectors match. The fingerprint holds the settings, not the
  ffmpeg arguments an encoder gets for them, so a change to fixed arguments alone does not re-encode finished segments.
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
  resolver. The base subpicture, button highlights and on-screen controls are egui textures and widgets
  painted after it in the same frame. (Raw `glutin`/`glow` would need `unsafe` in the player crate.)
- Tag detection and attachment loading through a small own EBML reader (top-level elements before the
  first cluster plus SeekHead targets; the payload is never read). Overlays come from `overlays.zip`
  through an own reader for stored entries (by exact name, CRC-checked). Size caps bound the manifest,
  the archive and decoded pixels. Everything is held in RAM.
- The `dvd-core` VM is shared with the packer.

**Runtime loop**

1. Tag present: load manifest and overlays and validate the manifest against the file (the packer's checks;
   any 1.x version). Any problem: plain playback with a notice, the problems in the log. Initialise GPRM 0..15 to 0 and SPRM to defaults.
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
  Not while a GPRM is in counter mode or the navigation timer runs: the VM's choice can then still change,
  so mpv stops at the cell end and the next cell starts with a seek.
- **Early video end:** menu cells often hold one video frame for the whole cell and have no audio, so mpv
  reaches `end` right after showing it. The player holds that frame for the rest of the cell's duration
  before the cell ends. `eof-reached` only counts after the cell's seek has completed.
- **mpv pause:** `keep-open-pause=no`; holding the frame at `end` never changes `pause`, which only the
  player and the user set.
- **Scrubbing** is locked while a button set is active. Transport search (seeking, scrubbing, chapter skip)
  ignores the PGC's UOP mask, as in libdvdnav; menu keys still follow it.
- **Still menus:** hold the last frame; keep overlay and input live; menu audio loops by seeking.

**Window and controls** (`crates/dvd-player/src/ui/`)

- **Chrome** (`window_chrome.rs`, `window_resize.rs`): Windows and Linux use a borderless window with an
  own title bar over the video (title, minimise, maximise/restore, close; drag via `StartDrag`, double click
  maximises) and invisible edge strips that hand resizing to the system (`BeginResize`), so snapping stays
  the system's. macOS keeps its traffic lights over a transparent full-size title bar. `--native-frame`
  falls back to the system frame. The title bar fades with the controls; fullscreen hides it.
- **Floating controls** (`osc_pill.rs`, `osc_pill_rows.rs`, `seek_bar.rs`): a rounded pill over the bottom
  of the video (the video keeps the whole window). Rows: the DVD group (Root Menu, Title Menu; Audio,
  Subtitles, Angle menus) for interactive files only; volume with mute, previous chapter / play-pause /
  next chapter, fullscreen; elapsed time, seek bar with chapter gaps and a hover time bubble, length.
  For interactive files the seek bar covers the current PGC (time and chapter marks from the seek guard's
  cell list) and is disabled when a seek would be refused.
- **Fade** (`osc_fade.rs`): controls show on any input and hide after 2.5 s without pointer or key
  input, unless the pointer is over them, a menu is open or no file is open; 0.2 s fade.
- **Track menus** (`track_menus.rs`): interactive files list the PGC's logical streams and the title's
  angles and send `SetAudio`/`SetSubpicture`/`SetAngle` to the VM (the stream marked is the one the VM
  really plays); plain files list mpv's tracks and set `aid`/`sid`.
- **Gestures** (`gestures.rs`): vertical scroll changes volume (5 % per line), horizontal scroll (or Shift
  + scroll) scrubs 5 s per line, sent at most every 80 ms. Scrubbing is refused while a menu is active.
- **Backdrop** (`backdrop_blur.rs` here and in `dvd-mpv-sys`): a GL pass blits the frame under the pill at
  half size, blurs it (four horizontal + vertical pass pairs with widening taps) and composites it with
  a rounded-rectangle mask and a dark tint, timed with GPU timer queries. `--backdrop auto` (default) keeps
  the blur while its median GPU time over 30 frames stays under 1.5 ms and otherwise switches to a flat
  translucent fill; `blur` and `flat` force one. macOS has no GPU timer queries, so `auto` keeps the blur there.
- **Plain-file mode:** mpv chapters for marks and chapter buttons, track menus, dropped subtitle files
  (`srt ass ssa vtt sub idx sup`) added with `sub-add`, any other dropped file opened.
- **Remembered volume** (`player_settings.rs`): volume and mute in `<config dir>/InterDVD/player.json`
  (`IDVD_PLAYER_SETTINGS` overrides), written at most once a second and on exit; `--mute` mutes one run
  without changing the remembered state.
- **Render timing:** mpv's render call never blocks for a frame's display time
  (`MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME = 0`, `video-timing-offset=0`), so the UI runs at the display
  rate (8.3 ms frame interval measured on a 120 Hz display with the controls and blur shown).
- **Verification hooks:** `--script` steps `pointer`, `click-control <name>` (real egui clicks injected
  through `raw_input_hook` at a named widget), `scroll`, `drop`, `measure-frames`, `backdrop`.

## 8. Packaging

| OS | Package | libmpv | Made by |
|---|---|---|---|
| Windows x86_64 | `.zip` (portable) and per-user `.msi` (WiX 5, `%LOCALAPPDATA%\Programs\InterDVD`) | zhongfly LGPL `libmpv-2.dll` next to the programs | `packaging/windows/make-windows-packages.ps1` |
| macOS arm64 | `.dmg` with `InterDVD Player.app` (libmpv in `Contents/Frameworks`), `InterDVD Packer.app`, command-line packer | own LGPL build (`-Dgpl=false`); the universal `.dmg` joins the arm64 and Intel slices with `lipo` | `tools/make-lgpl-libmpv.sh`, `packaging/macos/make-macos-dmg.sh` |
| Linux x86_64 | `.AppImage` (player; `packer` / `cli` arguments start the others) | own LGPL build in `usr/lib` | `tools/make-lgpl-libmpv.sh`, `packaging/linux/make-linux-appimage.sh` |

Every package holds the three programs, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES.html` (generated by
`cargo about` from cargo metadata, `packaging/third-party-notices/`) and a libmpv licence folder (LGPL
2.1/3 and GPL 3 texts, `SOURCE.txt` naming the exact sources). The packaging scripts place the FFmpeg 9.1 program
bundle with its licences and configuration (`ffmpeg/` beside the Windows programs, `Contents/Helpers/ffmpeg` and
`Command line/ffmpeg` on macOS, `usr/lib/interdvd/ffmpeg` in the AppImage). The scripts fail if an ffmpeg program ends up anywhere else in a package. libmpv is loaded at run time by file name (IDVD_LIBMPV, the
program's folder, then the bundle's library folder), so replacing the file replaces the library.
`.github/workflows/release.yml` runs `cargo deny check licenses` first, then the three package jobs, and
drafts a release whose notes say what is unverified. Steps: [deployment guide](deployment-guide.md).

## 9. Known limits

- The Linux AppImage was run only in containers (Ubuntu 22.04, 24.04 and Debian 13; Xvfb, software rendering).
  Its FFmpeg has no VAAPI encoder. It relies on desktop libraries that linuxdeploy leaves out (see the deployment guide).
- Encoders not verified on hardware: Intel Quick Sync, AMD AMF, VAAPI, H.264 VideoToolbox (macOS) and AV1 NVENC (this
  PC's RTX 3060 has no AV1 encoder). Their options come from the encoder help and have not been checked on a GPU.
- Windows packages were made and run on Windows 11; the macOS arm64 `.dmg` was made and run on one Apple
  Silicon Mac (macOS 27). The universal `.dmg` is unverified on Intel Macs. The Linux x86_64 AppImage was built
  on Ubuntu 22.04 and run in containers (software rendering); it has not run on a physical Linux desktop.
- The borderless window's drag, resize, snap and caption buttons were exercised by scripted clicks only;
  a person has to confirm them by hand on each OS (`--native-frame` is the fallback).
- The FFmpeg licence of the Windows libmpv (LGPL 3 per its build project) is not stated inside the DLL.
- Multi-angle and multi-VTS corpus discs are needed to verify acceptance criteria 4 and the per-domain
  audio mapping. Until then those paths are unverified.
- The synthetic-media spikes do not prove behaviour on real discs. Spike checks are repeated on the first real packed disc.
- `iDVD` is an Apple trademark; the public name is InterDVD.
