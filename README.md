# InterDVD

InterDVD turns a DVD-Video disc into a single Matroska file that keeps the disc's menus working,
and plays that file back with those menus.

- **`dvd-packer`** (CLI and GUI) reads a decrypted `VIDEO_TS` folder or ISO image and writes one `.mkv`
  with transcoded video, all audio and subtitle streams, and the navigation data for the menus.
- **`dvd-player`** plays that `.mkv` with working menus. Ordinary files play as a plain media player.

The same `.mkv` also plays as a plain, menu-first video in VLC, mpv or Plex.

Design and architecture: [docs/system-architecture.md](docs/system-architecture.md).

## Status

Early development. The workspace builds, but the packer and player do not yet convert or play discs.
Windows and macOS are the verified platforms. Linux builds are produced but not verified.

## Non-goals

- No decryption. Discs must already be decrypted (for example, a `VIDEO_TS` folder or ISO you have
  already processed). InterDVD does not break CSS or any other protection.
- No DVD-Audio, DVD-ROM extras, closed captions or karaoke extensions.
- No seamless mid-cell angle switching. Angle switching is a seek.

## Requirements

- Rust toolchain with edition 2024 support (`rustup`, current stable).
- **ffmpeg** on `PATH`, installed by you. InterDVD runs it as a subprocess and does not bundle it.
  Any build that includes the `dvdsub` decoder and the Matroska muxer works.
- **libmpv** for `dvd-player`. InterDVD links libmpv dynamically and needs an LGPL build (built with
  `-Dgpl=false`). Prebuilt GPL builds are not suitable.

## Build

```sh
cargo build --workspace
cargo test --workspace
```

Optional corpus test: point `IDVD_CORPUS` at a directory whose entries are discs (folders holding
`VIDEO_TS`, or `.iso` images). The test is skipped when the variable is unset.

```sh
IDVD_CORPUS=/path/to/discs cargo test -p dvd-parser --test corpus_consistency
```

## Inspect a disc

`inspect` reads a `VIDEO_TS` folder, a folder containing one, or an ISO 9660 image (UDF-only images
are rejected) and prints its structure: titles, chapters, PGCs, cells, streams and menus.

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
- `sector-map.json`: the sector ranges and segment of every cell.

Every unique cell is extracted once, however many PGCs play it. An interrupted run resumes: segments
already finished are skipped. At the end `extract` checks that the written sectors add up to the
cell address tables, that no cell was written twice and that every segment starts with a NAV pack;
it fails if a check does not hold. `--probe` also runs `ffprobe` on each segment and compares its
duration with the NAV timestamps (still menus hold only a few frames, so they are reported as outliers without failing the run).

Optional menu golden test: with `IDVD_CORPUS` set and `IDVD_GOLDEN_DIR` pointing at a folder outside
the repository, the rendered menu images are compared byte for byte with the goldens there;
`IDVD_GOLDEN_WRITE=1` writes new goldens (check them against a reference player first).

```sh
IDVD_CORPUS=/path/to/discs IDVD_GOLDEN_DIR=/path/to/goldens cargo test -p dvd-spu --test corpus_menu_golden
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
- ffmpeg is a separate program run by the user. Its licence does not apply to InterDVD's code.
- Rust crates linked into the binaries must be permissive. `deny.toml` enforces this.
