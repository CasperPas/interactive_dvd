---
phase: 2
title: "NRG backend parity tests"
status: completed
priority: P2
effort: "0.5d"
dependencies: [1]
---

# Phase 2: NRG Backend Parity Tests

## Overview

Prove a disc in NRG parses and reads byte-identically to the same disc
as folder and as `.iso`, across every supported sector layout — and
prove hostile NRG files fail cleanly. Synthetic builder only; the
user's 631 MB sample stays out of the repo (manual negative check in
phase 4).

## Requirements

- Functional: parity for layouts 2048, 2352-Mode1, 2352-Mode2F1,
  2448-Mode1 (+96 subchannel filler), 2336 (per phase-1 spike); data
  track after audio track(s) and in a second session (sample shape);
  `NERO` v1 footer variant; unaligned `read_at` across payload borders.
- Non-functional: builder encodes from the published layout/spec numbers
  (phase-01 spike output), not from parser internals; negative tests
  assert error kind and message content, mirroring `source_backends.rs`.

## Architecture

New test helper `crates/dvd-parser/tests/common/nrg_image_builder.rs`
beside `iso_image_builder.rs`: takes ISO bytes (from
`iso_with_video_ts(&fixture_files(), …)`), wraps each 2048 sector into
the chosen stored layout (sync/mode header, filler ECC, subchannel
filler — distinct filler bytes so a payload-offset bug cannot pass by
coincidence), prepends optional dummy audio tracks with their own
sector size, optionally inserts a pregap gap between index-0 and
index-1 offsets, then appends `CUEX`/`DAOX` (or `CUES`/`DAOI`),
`SINF`, `MTYP`, `END!`, and the footer. Options struct per variant;
keep the builder under ~250 lines, split variants by flag not by copy.

New test file `crates/dvd-parser/tests/nrg_source.rs` (keeps
`source_backends.rs` from bloating past usefulness).

## Related Code Files

- Create: `crates/dvd-parser/tests/common/nrg_image_builder.rs`
- Create: `crates/dvd-parser/tests/nrg_source.rs`
- Modify: none in `src/` expected (fixes from failures land here only
  if the bug is in phase-1 code — then fix phase 1's file, note it)

## Implementation Steps

1. Builder: sector wrapping for all layouts above + audio-track prefix
   + pregap + v1/v2 chunk tables + footer. Self-check: builder output
   for 2048/no-audio, opened as plain ISO, fails (chunk bytes are not
   ISO) — guards against a builder that accidentally emits ISO.
2. Parity: for each layout — `open_and_parse(nrg) == open_and_parse(iso)
   == open_and_parse(folder) == parse_disc(MemorySource)`, plus
   `list_files`, `file_size`, `VobSet` sector reads spanning
   `VTS_01_1.VOB`→`VTS_01_2.VOB` (reuse `source_backends` assertions).
3. Reader semantics: `NrgReader` reads at odd offsets crossing payload
   boundaries equal the ISO bytes; read at/past virtual EOF mirrors
   ISO-backend errors; `SeekFrom::End(0)` == virtual size.
4. Sample-shaped case: audio session (several tracks, 2448) + second
   session with the data track → opens, parses equal. Data track is
   track BCD 35-style numbering included to prove CUEX matching is by
   session+number, not position.
5. `NERO` v1 variant (DAOI 30-byte entries, u32 offsets) parity.
6. Negatives (each: `matches!(err, ParseError::NotDvdSource|Invalid)`
   + message substring): file < 12 bytes; footer offset past EOF;
   chunk length past EOF; no `END!`; track end past chunk-table start;
   stored size 2324 / Form 2 mode; audio-only image; TAO-only
   (`ETN2` chunks, no `DAOX` data track) → "track-at-once" message;
   DAO header claiming more tracks than chunk length holds; garbage
   footer → falls through to ISO → existing `NotDvdSource`;
   ISO9660-less data track (UDF-only inside NRG) → existing
   UDF-only/`no VIDEO_TS` error preserved through the NRG layer.
7. Run `cargo test -p dvd-parser` (new + existing suites).

## Success Criteria

- [x] All layouts + sample-shaped + v1 tests pass; folder/ISO/NRG/memory
      parses all equal.
- [x] Every negative case fails with the named error — no panics
      (`cargo test` would surface them), no hangs (chunk-walk caps).
- [x] Builder contains no reference to parser constants/offsets beyond
      spec literals (grep check).

## Risk Assessment

- Circular fixture (builder mirrors a parser bug) for 2336/Mode2F1
  layouts without a real-world sample. Signal: only synthetic evidence
  exists at ship time → phase 4 must state synthetic-only coverage
  honestly if no real DVD NRG could be produced; response is scope
  honesty, not more guessing.
- Filler bytes too uniform (all zeros) would hide offset errors →
  builder uses position-derived filler (sector index, byte index)
  and payload patterns already in `fixture_files()`; review step 2
  of builder self-check catches it.
