---
phase: 1
title: "NRG container reader"
status: completed
priority: P2
effort: "1d"
dependencies: []
---

# Phase 1: NRG Container Reader

## Overview

Pure-Rust NRG reading in `dvd-parser`: footer sniff, chunk-chain walk,
DAO track table, and a `Read + Seek` adapter that presents one data
track's payload sectors as a virtual ISO image for the existing
`Iso9660Source`. Wired into `dvd_parser::open()` by content sniff, not
by extension.

## Requirements

- Functional: DAO NRG, both footers (`NER5` v2/u64/`DAOX` 42-byte entries,
  `NERO` v1/u32/`DAOI` 30-byte entries); stored sector sizes 2048, 2336,
  2352, 2448; Mode 1 and Mode 2 Form 1 payloads; data track in any
  session, after any audio tracks/pregap.
- Non-functional: untrusted file — every offset/length/count bounds-checked
  against file size before use (same discipline as `iso9660_directory.rs`:
  caps, no length-trusting allocations); errors are `ParseError` naming
  path + byte offset; no new crate; `unsafe` stays forbidden.

## Architecture

New code in `crates/dvd-parser/src/source/`, following existing naming
(`iso9660_source.rs`, `folder_source.rs`): start with `nrg_source.rs`;
split into `nrg_chunks.rs` (footer + chunk walk + track table) and
`nrg_reader.rs` (virtual stream) if either passes ~200 lines.

- Chunk walk: read footer at EOF → first-chunk offset → iterate
  `{id: [u8;4], len: BE u32}` until `END!`, skipping unknown ids by
  length. Verify `offset + 8 + len <= chunk_table_end` per chunk; cap
  chunk count (e.g. 4096) and require `END!` before the footer.
- `DAOX`/`DAOI` header is 22 bytes (size-again, UPC/EAN 14, TOC type 2,
  first/last track); entry count derives from chunk length, never from
  the first/last fields alone. Per entry: sector size BE u16 @+12,
  index-0 offset @+18 (4 or 8 bytes), index-1 offset next, end offset
  last. Use **index-1** (track sector 0), never index-0 (pregap).
  ISO extents are **disc-absolute** LBAs on a mixed-mode CD (sample
  root extent 187051 = CUEX index-1 LBA 187030 + track sector 21) —
  cook deviation from the original track-relative assumption, found by
  the real-file smoke test: `NrgReader` presents a disc-absolute virtual
  stream (base = CUEX index-1 LBA, zero-filled before it) and
  `Iso9660Source::from_reader_at_lba` starts its descriptor scan at
  base + 16. For a single-track DVD image the base is 0 and behaviour
  is identical to a plain `.iso`.
  <!-- Updated: Cook phase 1 - disc-absolute LBA base from real-file smoke test -->
- Track validity: `index1 < end <= first_chunk_offset <= file_size`,
  `(end - index1) % sector_size == 0`, sector_size ∈ {2048, 2336, 2352,
  2448}; else `ParseError::Invalid { path, offset: chunk_offset }`.
  Virtual size = sectors × 2048, checked multiplication.
- Payload offset: 2048→0. 2352/2448→ probe sector 0: sync pattern
  `00 FF×10 00` then mode byte @+15 (1→16, 2→24). 2336→ spike-decided
  layout. Mode byte/form indicating Form 2 → `NotDvdSource` (no usable
  2048 payload). No sync where one is required → `Invalid` at track
  offset. Fallback if probe is inconclusive: accept the offset that puts
  a `CD001` descriptor at sector 16 (only one candidate can match).
- `NrgReader<R: Read + Seek> { inner, label, track_offset, stored_size,
  payload_offset, payload_len: 2048, virtual_size, pos }`: `read` loops
  sector-by-sector mapping `pos` → file offset (skipping ECC/subchannel
  bytes between payloads), short read only at virtual EOF; `seek`
  supports Start/Current/End, negative result → `InvalidData` io error
  wrapped as `ParseError::io`. Called under `Iso9660Source`'s mutex, so
  no internal locking needed.
- Data-track selection: candidates = tracks whose `CUEX` control byte
  has bit `0x40` (match by BCD track number within the same session);
  spike confirms against sample (audio entries `0x00`/`0x10` mode codes
  vs data `0x0F00` — do not rely on the undocumented mode code alone).
  Try candidates in order via `Iso9660Source::from_reader`; first
  success wins. No candidate or all fail ISO open → `NotDvdSource`
  naming sessions/tracks found; TAO-only file (ETNF/ETN2 present, no
  DAOX data track) → `NotDvdSource` "...track-at-once (TAO) NRG images
  are not supported...".
- `open()` dispatch (`source/mod.rs`): regular file → sniff footer in
  the file (last 12 bytes `NER5` checked first, then last 8 `NERO`;
  files < 12 bytes skip sniffing). Match → NRG path; no match → existing
  ISO path byte-for-byte unchanged. Extension is never consulted, so a
  misnamed `.iso`/`.nrg` still opens by content.

## Related Code Files

- Create: `crates/dvd-parser/src/source/nrg_source.rs` (and
  `nrg_chunks.rs` / `nrg_reader.rs` if split)
- Modify: `crates/dvd-parser/src/source/mod.rs` (modules, re-exports,
  `open()` dispatch)
- Modify (only if spike shows need): `crates/dvd-parser/src/error.rs`
  (doc comments; reuse `Invalid`/`NotDvdSource`, no new variant expected)
- Reference (unchanged): `iso9660_source.rs`, `iso9660_directory.rs`,
  `folder_source.rs`, `tests/source_backends.rs`

## Implementation Steps

1. Spike (throwaway script ok): decode the sample's chunk table with the
   numbers in `plan.md` as assertions — footer offset 631,912,032;
   data `DAOX` sector size 2448, index-1 430,676,640, end 631,912,032;
   CUEX data control `0x41`/track BCD; audio-entry mode codes. Confirm
   the 2336 layout from a published raw-sector table and record the
   decision as a comment + builder spec for phase 2.
2. Implement footer sniff + chunk walk + track table with bounds/caps.
3. Implement `NrgReader` (`Read`/`Seek`, cross-payload reads).
4. Implement data-track selection + ISO trial-open composition; wire
   `open()` dispatch; re-export like `Iso9660Source`.
5. `cargo test -p dvd-parser`: existing `source_backends` stays green
   (ISO path untouched); add minimal smoke test only if phase 2 builder
   lands early — full coverage is phase 2.

## Success Criteria

- [x] `open()` on a hand-built minimal NRG (phase-2 builder or inline
      bytes) returns a source whose `list_files()` matches the ISO's.
- [x] Every offset/length from chunk data is checked against file size;
      no `unwrap`/panic path reachable from file bytes (grep the diff).
- [x] ISO-folder behaviour unchanged: `cargo test -p dvd-parser` green.

## Risk Assessment

- DAOX field offsets misread (v1 vs v2 entry sizes differ). Signal: spike
  numbers disagree with sample bytes → stop, re-derive from published
  tables; do not ship a reader validated only against its own builder
  (builder+parser sharing one wrong layout is the circular-fixture trap —
  phase 2 builder must encode from the spec/sample numbers, not by
  calling parser constants).
- Nero mode-code semantics undocumented → mitigation above: CUEX control
  bit primary, ISO trial-open as arbiter, silent on mode codes.
- v1 `NERO` 32-bit offsets on >4 GiB DVD images overflow by construction;
  bounds checks turn that into a clean `Invalid`, accepted limitation.
