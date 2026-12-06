---
title: "Phase 4: VOB Walker, Angles and Subpicture Rendering"
status: todo
priority: P1
effort: "2.5w"
dependencies: [2]
---

# Phase 4: VOB Walker, Angles and Subpicture Rendering

## Overview

Walk the VOB sets pack by pack, cut them into per-segment program streams (one per
contiguous run of cells, angles separated), collect time-ranged button sets from NAV packs,
and render menu subpictures into base/select/action PNGs.

## Context Links

- Design sections 4 (pipeline steps 3 and 4), 5 (attachments), 6 (`button_sets`)
- Plan note: angles are separate cells in an angle block (see `plan.md`, design refinements)

## Requirements

- [ ] Every unique (domain, VOB ID, Cell ID) extracted exactly once, however many PGCs reference it
- [ ] Interleaved (multi-angle) units routed to the right cell by the VOB/Cell ID in each NAV pack
- [ ] Button sets carry validity times relative to their cell start, not absolute PTS
- [ ] Highlights rendered exactly as a player would: same pixels as the base subpicture, recoloured inside the button rect
- [ ] Extraction is streaming: constant memory, progress events, resumable per segment

## Architecture

```text
crates/dvd-parser/src/vob/
  pack_reader.rs          2048-byte packs, pack/system/PES headers, private stream 1 substream ids
  nav_pack.rs             detect NAV pack, split PCI / DSI
  pci.rs                  PCI_GI (VOBU start/end PTM), HLI: status, start/end PTM, button colour table,
                          button groups, per-button rect, colour group, auto-action, nav links, command
  dsi.rs                  DSI_GI (VOB ID, Cell ID, cell elapsed time), SML_PBI / ILVU flags, SML_AGLI
  segment_plan.rs         Disc -> Vec<Segment>: contiguous cells of one VOB ID; angle cells stand alone
  cell_extractor.rs       route each VOBU to its segment file by (VOB ID, Cell ID)
  button_set_collector.rs merge consecutive identical HLI into [from, to) ranges per cell
  subpicture_demux.rs     collect SPU packets per stream id, reassemble SPU units with PTS

crates/dvd-spu/src/
  spu_unit.rs             control sequences (display area, colours, contrast, start/stop, forced)
  rle_decode.rs           2-bit RLE, top/bottom fields
  palette.rs              PGC YCbCr palette -> RGBA
  render_button_set.rs    base PNG; per button select/action PNG (recolour by colour group)
  overlay_archive.rs      write overlays.zip (stored), stable names, dedup identical images
  vobsub_writer.rs        .idx/.sub for title subpictures (required: spike C took the fallback, see `plans/reports/spike-results-261206.md`)
```

Work directory produced by extraction (input of phase 5):

```text
work/
  segments/<domain>-v<vob>-c<first>..<last>.vob     program stream, video + audio + title subpictures
  segments/<same>.json    cells: [{ vob, cell, first_pts, last_pts, sectors }], streams present
  button-sets.json        [{ cell_ref, from, to, stream, buttons[...] }]  (times relative to cell start)
  overlays.zip
  sector-map.json         (domain, vob, cell) -> sector ranges
```

Rules
- A segment breaks at a VOB ID change, at any non-contiguous sector jump, and around every angle-block cell.
- Button group choice: pick the group matching the title's display mode; store one group per button set in v1.
- Menu-domain subpicture streams feed the PNG renderer only and are not written into segment files.
- The cell address table, not the PGC first/last sector fields, is the authority for which sectors belong to a cell; NAV pack IDs are the cross-check.

## Related Code Files

- Create: files listed above in `dvd-parser/src/vob/` and `dvd-spu/src/`
- Create: `crates/dvd-packer-cli/src/commands/extract.rs` (debug command: run steps 3 and 4 only)
- Modify: `crates/dvd-core/src/manifest/button_set.rs` if fields are missing
- Create: tests with synthetic packs and synthetic SPU units; golden PNG comparison on corpus menus

## Implementation Steps

1. `pack_reader.rs`, `nav_pack.rs`, `pci.rs`, `dsi.rs` with unit tests on hand-built packs.
2. `segment_plan.rs`; test on fixture discs including an angle block.
3. `cell_extractor.rs`; verify per corpus disc that the sum of extracted sectors equals the sum of C_ADT ranges and each segment file starts with a NAV pack.
4. Sanity check each segment with `ffprobe` (streams found, duration close to the IFO cell times).
5. `button_set_collector.rs`: handle HLI status (none / new / unchanged / commands-only change), convert PTM to cell-relative seconds.
6. `subpicture_demux.rs`, `spu_unit.rs`, `rle_decode.rs`, `palette.rs`.
7. `render_button_set.rs` and `overlay_archive.rs`; compare rendered menus by eye against a reference player screenshot for each corpus menu, then freeze as golden images.
8. `vobsub_writer.rs`: `.idx` with the PGC palette, timestamps and file positions, plus `.sub`, per title subpicture stream.
9. `extract` command with progress output.

## Todo

- [ ] Pack, PCI and DSI parsing
- [ ] Segment plan and cell extractor
- [ ] Button set collection
- [ ] SPU demux, decode, palette
- [ ] Button set rendering and overlays.zip
- [ ] VobSub writer
- [ ] `extract` command, tests, golden images

## Success Criteria

- Extracted sector total equals C_ADT total on every corpus disc; no cell extracted twice.
- On a multi-angle disc, each angle's segment plays as a clean, single-angle stream in mpv.
- Rendered base/select/action images match reference player screenshots for every corpus menu.
- Button rects, nav links and commands in `button-sets.json` match the oracle's highlight data.

## Risk Assessment

- **No multi-angle disc in the corpus (confirmed).** Angle code is tested on synthetic packs only. The user needs to source a multi-angle disc; until one is run through extraction, the angle success criterion stays open and the phase closes as "angles unverified", not done.
<!-- Updated: Validation Session 1 - corpus has animated menus only -->
- **Seamless-branching and interleaved non-angle blocks.** Signal: segment sanity check shows timestamp jumps or truncated duration. Response: split the segment at the discontinuity; record the disc as a fixture.
- **Menus whose buttons are pure highlight with empty base subpicture, or animated subpictures.** Response: base PNG may be fully transparent; one button set per HLI range already covers changing subpictures.
- **Bad sectors / protection padding.** Response: non-NAV garbage inside a cell range is skipped with a warning; fake cells never referenced by any PGC are extracted anyway but reported.

## Security Considerations

Pack and SPU parsers treat sizes and offsets as untrusted; RLE output is clamped to the
display area; zip entry names are generated, never taken from input.

## Next Steps

Phase 5 consumes the work directory.
