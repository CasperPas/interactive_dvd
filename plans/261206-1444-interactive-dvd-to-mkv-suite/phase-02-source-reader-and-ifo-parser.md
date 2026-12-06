---
title: "Phase 2: Source Reader and IFO Parser"
status: completed
priority: P1
effort: "1.5w"
dependencies: [1]
---

# Phase 2: Source Reader and IFO Parser

## Overview

Pure-Rust reading of a DVD-Video source (folder or ISO image) and full parsing of
`VIDEO_TS.IFO` and every `VTS_xx_0.IFO` into typed structures, exposed through
`dvd-packer-cli inspect`.

## Context Links

- Design sections 3 (licensing), 4 (pipeline steps 1 and 2), 8 (workspace)
- Format reference: the public DVD-Video IFO layout notes (dvd.sourceforge.net "dvdinfo"), cross-checked against libdvdread's `ifo_types.h` field names (read for reference only, no code copied)

## Requirements

- [x] One `DvdSource` trait: list `VIDEO_TS` files, read a file by name at an offset, read sectors of a logical title/menu VOB set
- [x] Folder backend and ISO 9660 backend; UDF-only image returns a clear error
- [x] `.BUP` used automatically when an `.IFO` is missing or fails validation
- [x] All tables needed by later phases parsed (list below)
- [x] No panics on malformed input: every offset bounds-checked, errors carry file name and offset

## Architecture

```text
crates/dvd-parser/src/
  lib.rs
  source/
    mod.rs                    DvdSource trait, open(path) auto-detect
    folder_source.rs          VIDEO_TS directory (case-insensitive names)
    iso9660_source.rs         primary volume descriptor, directory records, file extents
    vob_set.rs                VTS_xx_1..9.VOB as one logical sector space; menu VOB separately
  ifo/
    mod.rs                    parse_disc(&dyn DvdSource) -> Disc
    byte_reader.rs            big-endian cursor with bounds checks
    bcd_time.rs               BCD hh:mm:ss:ff + frame-rate bits
    vmgi.rs                   VMGI_MAT, first-play PGC, TT_SRPT, VMGM PGCI_UT, PTL_MAIT, VTS_ATRT
    vtsi.rs                   VTSI_MAT, PTT_SRPT, PGCIT, VTSM PGCI_UT, VTS_TMAPT
    pgc.rs                    PGC header, command tables (raw 8 bytes), program map,
                              cell playback table, cell position table, stream control tables, palette
    cell_address_table.rs     C_ADT and VOBU_ADMAP
    stream_attributes.rs      video / audio / subpicture attributes, language codes
  model.rs                    Disc, Vmg, Vts, Pgc, CellPlayback, CellAddress, ...
```

Tables to cover: TT_SRPT, PTT_SRPT, PGCIT, PGCI_UT (language units), C_ADT, VOBU_ADMAP,
PGC command tables (pre, post, cell), program map, cell playback (block mode/type, seamless
flags, still time, cell command number, first/last sector), cell position (VOB ID, Cell ID),
audio and subpicture stream control tables, palette, prohibited user operations, PGC still
time, playback mode, next/prev/goup PGC numbers, video/audio/subpicture attributes.

Commands stay as raw `[u8; 8]` here; decoding belongs to phase 3.

## Related Code Files

- Create: everything listed under `crates/dvd-parser/src/`
- Create: `crates/dvd-packer-cli/src/main.rs`, `commands/inspect.rs` (`clap`)
- Create: `crates/dvd-parser/tests/` with hand-built byte fixtures

## Implementation Steps

1. `byte_reader.rs` and `bcd_time.rs` with unit tests.
2. `DvdSource` trait and `folder_source.rs`.
3. `vmgi.rs` then `vtsi.rs` then `pgc.rs`, each tested against hand-built fixtures (small byte arrays built in the test, no copyrighted data in the repo).
4. `cell_address_table.rs`, `stream_attributes.rs`.
5. BUP fallback and structural validation (identifier strings, table end addresses inside the file).
6. `iso9660_source.rs` and `vob_set.rs`; verify by packing a corpus `VIDEO_TS` folder into an ISO and asserting the parsed `Disc` equals the folder parse.
7. `inspect` command: human-readable tree (titles, chapters, PGCs, cells, streams, menus) and `--json` full dump.
8. Corpus test (skipped when `IDVD_CORPUS` is unset): every disc parses, every PGC cell's (VOB ID, Cell ID) exists in C_ADT, sector ranges lie inside the VOB set.

## Todo

- [x] Byte reader, BCD time
- [x] Source trait, folder and ISO backends, VOB set
- [x] VMGI, VTSI, PGC, address tables, attributes
- [x] BUP fallback and validation
- [x] `inspect` command (tree and JSON)
- [x] Fixture tests and corpus test

## Success Criteria

- `dvd-packer-cli inspect <path>` prints the full structure for every corpus disc, folder and ISO alike.
- Folder parse equals ISO parse for the same disc.
- Title count, chapter counts and durations match a reference tool (for example `lsdvd` or VLC's title list) on every corpus disc.
- `cargo test` and `cargo deny check licenses` pass.

## Risk Assessment

- **Spec misreadings** (off-by-one offsets, 1-based indices). Signal: corpus consistency test fails or counts differ from the reference tool. Response: fix against the public layout notes; phase 3's oracle is the second check.
- **Discs with odd tables** (empty PGCI_UT, zero-length VTS, padding cells). Signal: parse error on a corpus disc. Response: tolerate and warn rather than fail, record the case as a fixture.
- **ISO 9660 crate licence or quality.** Response: the needed subset (PVD, directory records, extents) is small enough to write in-crate; prefer that over an unvetted dependency.

## Security Considerations

Input files are untrusted binary data: no `unsafe`, bounds-checked reads, table counts capped
by file size before allocation.

## Next Steps

Unblocks phase 3 (VM) and phase 4 (VOB walking); those two can overlap.
