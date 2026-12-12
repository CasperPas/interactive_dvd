# InterDVD

InterDVD turns a DVD-Video disc into a single Matroska file that keeps the disc's menus working,
and plays that file back with those menus.

- **`dvd-packer`** (CLI and GUI) reads a decrypted `VIDEO_TS` folder or ISO/NRG image and writes one `.mkv`
  with transcoded video, all audio and subtitle streams, and the navigation data for the menus.
- **`dvd-player`** plays that `.mkv` with working menus. Ordinary files play as a plain media player.

The same `.mkv` also plays in VLC, mpv or Plex without working menus: the menu video first, then the titles, in disc order.

Using the packages: [docs/user-guide.md](docs/user-guide.md). Design and architecture:
[docs/system-architecture.md](docs/system-architecture.md). File format:
[docs/manifest-format.md](docs/manifest-format.md). Look and feel:
[docs/design-guidelines.md](docs/design-guidelines.md). Making packages:
[docs/deployment-guide.md](docs/deployment-guide.md).

Project page with the downloads: <https://casperpas.github.io/interactive_dvd/>.

## Status

Early development. `dvd-packer-cli pack` and the `dvd-packer-gui` window convert a disc into one
interactive `.mkv`; `dvd-player` plays it with its menus behind floating on-screen controls in a
chromeless window. The packages include FFmpeg 9.1 (LGPL 2.1 or later) as a separate, replaceable program.
Packages: Windows `.zip` and `.msi`, made and run on Windows 11 with the packaged FFmpeg (the `.msi` was
extracted, not installed; installing over 0.1.0 and a clean Windows machine are untested); macOS Apple
Silicon `.dmg` (made and run on an M5 Pro, macOS 27.0.1, with the bundled FFmpeg;
the universal `.dmg` is unverified on Intel Macs); Linux x86_64 `.AppImage` built on Ubuntu 22.04 with the
bundled FFmpeg 9.1, and run in fresh Ubuntu 22.04, Ubuntu 24.04 and Debian 13 containers (Xvfb, software
rendering, no ffmpeg or libva installed): the packer encodes a test disc with SVT-AV1, and the player plays
the packed file's menu. The Linux package has not run on a physical desktop; its FUSE mount, GPU encoders
and hardware decoding are untested, and the included FFmpeg has no VAAPI encoder. The GitHub release workflow
makes every package.

## Non-goals

- No decryption. Discs must already be decrypted (for example, a `VIDEO_TS` folder or ISO you have
  already processed). InterDVD does not break CSS or any other protection.
- No DVD-Audio, DVD-ROM extras, closed captions or karaoke extensions.
- No seamless mid-cell angle switching. Angle switching is a seek.

## Requirements

- Rust toolchain with edition 2024 support (`rustup`, current stable).
- **ffmpeg** for packing. The packages carry FFmpeg 9.1 beside the packer and use it. Outside a package
  (for example `cargo run`), ffmpeg 6 or later (or a 2023+ snapshot) is needed on `PATH`, or pass
  `--ffmpeg`. It runs as a subprocess and must have the concat, mpeg, Matroska and VobSub demuxers, the
  Matroska and ffmetadata muxers, and the encoder you choose. The lookup order is the ffmpeg you choose, the
  bundled copy, then `PATH`. The bundled build has no x264 or x265 (GPL): for those, install a GPL ffmpeg
  yourself and choose it.
- **libmpv** for `dvd-player`. InterDVD loads libmpv at run time and needs an LGPL build (built with
  `-Dgpl=false`). Prebuilt GPL builds are not suitable. On Windows, `tools/fetch-libmpv.ps1` downloads
  the pinned `mpv-dev-lgpl-x86_64` build (zhongfly/mpv-winbuild), checks its SHA-256 and unpacks it into
  `third_party/libmpv/` (git-ignored; needs `7z` on `PATH`). The workspace builds without it.
  On macOS, `tools/make-lgpl-libmpv.sh PREFIX` builds it (FFmpeg, libplacebo and mpv, pinned by SHA-256;
  needs `brew install meson ninja nasm pkg-config libass` and `python3 -m pip install jinja2`), and
  `--libmpv PREFIX/lib/libmpv.2.dylib` or `IDVD_LIBMPV` points the player at it. Running from source on
  macOS, ffmpeg comes from `brew install ffmpeg` (the packer finds it in the Homebrew folders even when
  started from Finder). The macOS package carries its own FFmpeg.

## Build

```sh
cargo build --workspace
cargo test --workspace
```

Optional corpus test: point `IDVD_CORPUS` at a directory whose entries are discs (folders holding
`VIDEO_TS`, or `.iso`/`.nrg` images). The test is skipped when the variable is unset.

```sh
IDVD_CORPUS=/path/to/discs cargo test -p dvd-parser --test corpus_consistency
```

## Inspect a disc

`inspect` reads a `VIDEO_TS` folder, a folder containing one, an ISO 9660 image, or a Nero NRG
(disc-at-once) image (UDF-only images and track-at-once NRG images are rejected) and prints its
structure: titles, chapters, PGCs, cells, streams and menus.

```sh
cargo run -p dvd-packer-cli -- inspect /path/to/VIDEO_TS
cargo run -p dvd-packer-cli -- inspect /path/to/disc.iso --json > disc.json
```

`--json` dumps every parsed table, with navigation commands kept as raw 16-digit hex.
If an `.IFO` file is missing or damaged, its `.BUP` backup is used and a warning is printed.

## Extract a disc

`extract` runs the first half of packing: it walks every VOB pack by pack and fills a work
directory that the encode and mux steps read later.

```sh
cargo run --release -p dvd-packer-cli -- extract <SOURCE> [--out <DIR>] [--probe]
cargo run --release -p dvd-packer-cli -- extract /path/to/VIDEO_TS --out work --probe
```

The work directory (default `work`) holds:

- `segments/<domain>-v<vob>-c<first>..<last>.vob`: one MPEG program stream per run of contiguous
  cells (angle cells each get their own), with a `.json` record beside it (cells, PTS, sectors,
  streams, button sets) and, for title subpicture streams, a VobSub pair `.sp<n>.idx` / `.sp<n>.sub`
  carrying the PGC palette;
- `button-sets.json`: every menu button set with its validity relative to the cell start;
- `overlays.zip` (and its staging folder `overlays/`): base, selected and activated button images;
- `sector-map.json`: the sector ranges and segment of every cell;
- `source.json`: the disc the folder belongs to (a hash of the IFO files, the VOB names and sizes).

Every unique cell is extracted once, however many PGCs play it. An interrupted run resumes: segments
already finished are skipped. A work directory is only reused for the disc it was made from: a
different disc, or a non-empty folder without `source.json` (for example one made by an older
version), is refused with an error naming the folder; remove it or choose another. At the end `extract` checks that the written sectors add up to the
cell address tables, that no cell was written twice and that every segment starts with a NAV pack;
it fails if a check does not hold. `--probe` also runs `ffprobe` on each segment and compares its
duration with the NAV timestamps (still menus hold only a few frames, so they are reported as outliers without failing the run).

Optional menu golden test: with `IDVD_CORPUS` set and `IDVD_GOLDEN_DIR` pointing at a folder outside
the repository, the rendered menu images are compared byte for byte with the goldens there;
`IDVD_GOLDEN_WRITE=1` writes new goldens (check them against a reference player first).

```sh
IDVD_CORPUS=/path/to/discs IDVD_GOLDEN_DIR=/path/to/goldens cargo test -p dvd-spu --test corpus_menu_golden
```

## Pack a disc

`pack` turns a disc into one `.mkv`: it extracts the work directory (as `extract` does), encodes
every segment with ffmpeg (keyframe at each cell start), measures the encoded timestamps, builds
and validates the manifest, muxes video, one audio/subtitle track per (domain, stream), chapters,
tags and the four attachments in one ffmpeg call, then reads the file back and checks it before
renaming it into place.

```sh
cargo run --release -p dvd-packer-cli -- pack <SOURCE> -o <OUT.mkv> [--work <DIR>] [options]
cargo run --release -p dvd-packer-cli -- pack /path/to/VIDEO_TS -o disc.mkv --preset fast-hevc-hardware --jobs 2
cargo run --release -p dvd-packer-cli -- pack --list-presets
```

| Option | Meaning |
|---|---|
| `--preset` | `archival-av1` (SVT-AV1 CRF 24, 10-bit, default), `fast-hevc-hardware` (first working NVENC, QSV, AMF or VideoToolbox HEVC encoder, CRF 24, bwdif), `balanced-upscale` (SVT-AV1 CRF 24, 10-bit, bwdif, 1080 lines) |
| `--video-codec` | override, by the name `pack --list-encoders` shows (e.g. `svt-av1`, `hevc-nvenc`, `av1-amf`, `x265`) |
| `--encoder-option` | advanced option of the chosen encoder, `ID=VALUE` (repeatable); `ffmpeg:NAME=VALUE` passes an extra ffmpeg option the encoder lists, within the limits of the Extra options box (see [docs/user-guide.md](docs/user-guide.md)) |
| `--list-encoders`, `--list-presets` | print the encoders with their test result, or the presets this ffmpeg can use, and exit (`pack --list-encoders`) |
| `--list-encoder-options [CODEC]` | the advanced options of one encoder, or of every encoder with `all` (`pack --list-encoder-options svt-av1`) |
| `--quality`, `--speed` | CRF / constant quality; encoder speed preset |
| `--ten-bit`, `--deinterlace`, `--upscale` | `true`/`false`; `off`/`yadif`/`bwdif`; `true`/`false` |
| `--audio`, `--lpcm`, `--audio-bitrate` | AC3/DTS/MPEG: `copy`/`opus`/`aac`; LPCM: `flac`/`opus`/`aac`; kbit/s |
| `--exclude-track TAG` | leave a track out, e.g. `vts1t/audio/1`, `vts1t/subpicture/0` (repeatable) |
| `--track-audio TAG=CODEC` | per-track audio codec, e.g. `vts1t/audio/0=opus` (repeatable) |
| `--jobs` | segments encoded at the same time |
| `--skip-title N`, `--skip-pgc KEY` | leave out titles or PGCs (repeatable) |
| `--first-play` | new first-play target: `title:N`, `menu:vmgm:<menu>`, `menu:vts<N>:<menu>`, `vmgm-pgc:N` |
| `--ffmpeg` | ffmpeg binary or folder (default: the bundled copy, then `PATH`) |
| `--work` | work directory (default: `<output>.work` beside the output, e.g. `disc.work` for `disc.mkv`) |

Each encoder is found per machine: the encoders listed are the ones that pass a test encode here, and
`pack --list-encoders` says why the others are missing. An unusable encoder given with `--video-codec`
fails up front and names the software encoder (SVT-AV1) to use instead. `--encoder-option` values are
checked against the encoder before the pack starts; a bad value stops it at once. The option IDs and
ranges are in `pack --list-encoder-options`. Ctrl-C cancels (ffmpeg is stopped). Rerunning the same
command resumes: extracted segments and segments already encoded with the same settings (and the
same disc sectors) are reused. A work directory made for another disc is refused, never wiped. A
successful pack removes its default work directory; one given with `--work` is kept, as is the work
directory of a cancelled or failed pack. Corpus test of pack, cancel, resume and
manifest rebuild (work in `IDVD_PACK_SCRATCH`, default the system temp folder):

```sh
IDVD_CORPUS=/path/to/discs cargo test --release -p dvd-transcode --test corpus_pack
```

## Pack a disc with the GUI

`dvd-packer-gui` is a single window over the same pack job as `dvd-packer-cli pack`; it holds no
conversion logic of its own, so a pack made in the window equals the CLI pack with the same options.

```sh
cargo run --release -p dvd-packer-gui
```

- **Top bar:** open a `VIDEO_TS` folder or disc image (buttons, or drop it on the window). The badge
  shows titles, menu PGCs, runtime, standard, resolution, frame rate and aspect. The output `.mkv`
  defaults to the disc name in the last output folder (your home folder at first); its work folder
  is `<name>.work` beside it, removed when the pack succeeds.
- **ffmpeg row:** the detected ffmpeg, its version, where it comes from (included, from `PATH`, or chosen by
  you) and the video encoders that work (hardware encoders must pass a test encode), or the problem and a
  picker for the binary. Hover the word ffmpeg for its licence line.
- **Summary / Presets:** the presets usable with this ffmpeg and the settings that will be used.
- **Video:** encoder (only the working ones, grouped Hardware and Software; the others are under "Not
  available here"), quality 18 to 32, speed preset, 10-bit, deinterlacing, upscale to 1080 lines, parallel
  encodes.
- **Video > Advanced (N changed):** closed by default. The encoder's own options (rate control: constant
  quality or average bitrate with an optional peak; keyframe interval; and the rest listed by
  `pack --list-encoder-options`), an Extra options box (one `name=value` per line, for an ffmpeg option the
  encoder lists), **Test settings** (encodes one second with these settings, as Start will) and **Reset to
  defaults**. A bad value is shown in the window and refused when you start.
- **Audio and Subtitles:** what AC3/DTS/MPEG and LPCM audio become, then per track whether it is
  included and whether it is copied or re-encoded (`--exclude-track`, `--track-audio` in the CLI).
- **Structure:** the tree of titles (chapters, angles), first play, menus, PGCs and cells, with a
  skip box per title and PGC and a new first-play target; the manifest check of these options is
  shown before you start (the pack checks the finished manifest again).
- **Footer:** Parsing, Extracting overlays, Encoding and Packing bars with the time left and the
  encoder's frame rate; Cancel stops ffmpeg at once, Resume runs the same pack again and reuses
  everything already finished. A pack that was still running when the window closed is offered
  for resume at the next start.

Settings (ffmpeg location, encoder settings, output folder, an unfinished pack) are saved in
`%APPDATA%\InterDVD\packer-gui.json` on Windows and `~/.config/InterDVD/packer-gui.json` elsewhere;
`IDVD_GUI_SETTINGS` points at another file.

Development option: `--script <file>` runs window actions from a file (open, preset, output, tab,
screenshot, start, cancel, resume, waits, quit; the command list is in
`crates/dvd-packer-gui/src/automation_script.rs`) and logs what happened, for checks without a
person at the screen:

```sh
IDVD_GUI_SETTINGS=/tmp/gui.json cargo run --release -p dvd-packer-gui -- --script check.txt
```

## Play a file

```powershell
powershell -ExecutionPolicy Bypass -File tools/fetch-libmpv.ps1   # once, Windows
cargo run -p dvd-player -- path/to/disc.mkv
```

An `.mkv` carrying the InterDVD tag plays with its menus; any other file (or `--plain`) plays as
plain media. A file whose menus cannot be used (newer format, damaged attachments) plays plainly with
a notice. Open files with `O`, the Open button, or by dropping them on the window.

| Key | Interactive file | Plain file |
|---|---|---|
| Space | pause / play | pause / play |
| Arrows | move the menu highlight when buttons are shown, else seek (left/right 5 s, up/down 60 s) | seek |
| Enter, 1..9 | activate the highlight / select button n | - |
| Mouse | hover highlights a button, click activates it | - |
| M / T | root menu / title menu | - |
| Backspace | resume the title from a menu | - |
| PageDown or N / PageUp or P | next / previous chapter | same |
| C | seek range: whole title / current chapter | - |
| A / S / G | cycle audio / subtitles / angle | audio / subtitles |
| O, F, H, Q | open, fullscreen, show/hide controls, quit | same |
| Wheel / trackpad | vertical: volume; sideways or Shift: scrub 5 s per step (locked during menus) | same |

Seeking stays inside the current PGC (or the current chapter alone, with the `Seek: Title`/`Seek: Chapter` button, the C key or `--seek-scope`; the choice is remembered) and is refused over menus and in stills. The disc's user-operation prohibitions do not block seeking or chapter skip (a locked intro clip stays skippable); menu keys still follow them.
The on-screen controls (Root Menu, Title Menu, Audio, Subtitles, Angle for DVD files; transport, volume,
seek bar with chapter marks, fullscreen) fade after 2.5 s without input. Dropping a subtitle file on a
plain file adds it; any other dropped file is opened. Volume and mute are remembered
(`IDVD_PLAYER_SETTINGS` overrides the settings file).

libmpv is found through `--libmpv <PATH>`, `IDVD_LIBMPV`, the executable's folder, then
`third_party/libmpv/`. Other options (`dvd-player --help`): `--mute` (this run only), `--no-hud`,
`--native-frame` (system window frame), `--backdrop auto|blur|flat` (controls' background), `--seek-scope pgc|program` (seek range for this run), `--seed`,
and the verification options below.

Verification: `--script <FILE|DIR>` runs player scripts: the `trace` scenario steps (`start`,
`wait-buttons`, `activate`, ...) against real playback, plus `sleep`, `key`, `hover`, `click`,
`hover-button`, `click-button`, `seek`, `capture` (window), `screenshot` (decoded frame), `play-cell`
(play a timeline unit's tail and stop at its end), `pointer`, `click-control <name>` (a real click on a
named on-screen control), `scroll`, `drop`, `measure-frames`, `backdrop`, `log` and `quit` (reference:
`dvd_player::script`).
`--trace <DIR>` writes the same JSONL traces as `dvd-packer-cli trace`, `--capture-dir <DIR>` receives
images, `--capture-cell-ends` screenshots the held frame at every cell end, `--exit-after-script` closes
the window when done.

```sh
cargo run -p dvd-player -- disc.mkv --mute --script crates/dvd-core/tests/scenarios --trace traces/live --exit-after-script
```

## Trace a disc

`trace` builds the navigation manifest of a disc, runs the VM through scripted scenarios and
writes one JSONL navigation trace per run (one line per state change), for diffing against a
reference player.

```sh
cargo run -p dvd-packer-cli -- trace <SOURCE> <SCENARIO>... [--out <DIR>] [--seed <N>] [--registers]
cargo run -p dvd-packer-cli -- trace /path/to/VIDEO_TS crates/dvd-core/tests/scenarios --out traces
```

A scenario argument is a `.txt` file or a directory of them; the generic set lives in
`crates/dvd-core/tests/scenarios`. Output goes to `<DIR>/<scenario>.jsonl` (default `traces`);
`for-each-button` scenarios write `<scenario>.b<n>.jsonl` per button. `--seed` fixes the
random/shuffle draws (default 0) and `--registers` adds the 16 GPRMs to every line. The scenario
grammar and every trace field are documented in the `dvd_core::trace` module docs
(`cargo doc -p dvd-core --open`).

Trace parity (dev only): `tools/oracle/` holds a libdvdnav-based reference that writes the same
traces. It is GPL-linked, outside the workspace and never shipped; see
[tools/oracle/README.md](tools/oracle/README.md) to build it under MSYS2. Then run both sides and
diff the normalised traces (generic set by default; `crates/dvd-core/tests/disc_scenarios` holds
deeper menu and chapter scenarios):

```sh
python tools/trace-diff.py /path/to/VIDEO_TS [SCENARIO.txt | DIR]... [--out traces/parity]
```

A difference fails the run unless the scenario file declares it with `# accept-diff <label-glob>
<reason>`.

Licence gate (must pass before any release):

```sh
cargo install cargo-deny --locked
cargo deny check licenses
```

## Licence

InterDVD's own code is licensed under the [Apache licence, version 2.0](LICENSE).
Copyright 2026 Le Tuan Linh (see [NOTICE](NOTICE)).

Third-party components:

- libmpv is used under the LGPL. Ship or allow replacement of the shared library as the LGPL requires.
- ffmpeg runs as a separate program. Its licence does not apply to InterDVD's code.
- Rust crates linked into the binaries must be permissive. `deny.toml` enforces this.
- FFmpeg 9.1 ships in the Windows packages as a separate program (LGPL 2.1 or later, built without
  `--enable-gpl`, `--enable-nonfree` or `--enable-version3`). Its licences are in the packages, and its source
  archive is published beside them ([docs/deployment-guide.md](docs/deployment-guide.md)); it can be replaced.
