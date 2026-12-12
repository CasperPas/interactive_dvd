---
phase: 3
title: "CLI, GUI and corpus surfaces"
status: completed
priority: P2
effort: "0.25d"
dependencies: [1]
---

# Phase 3: CLI, GUI and Corpus Surfaces

## Overview

Every user-facing surface that names `.iso` as the only image format
learns `.nrg`. Logic already flows through `dvd_parser::open()`
(phase 1), so this phase is text, picker filters, and corpus-test
disc discovery — plus verifying the GUI drag-drop path has no
extension allowlist blocking `.nrg`.

## Requirements

- Functional: CLI `--help` for inspect/extract/trace/pack names NRG;
  GUI open button (labelled exactly "Open disc image…" — validation
  session 1) + native filter accept `.iso`/`.nrg`; drag-drop
  accepts `.nrg`; GUI error/help strings mention NRG; corpus tests
  (`IDVD_CORPUS`) treat `.nrg` entries as discs.
  <!-- Updated: Validation Session 1 - button label fixed as "Open disc image…" -->
  <!-- Updated: Validation Session 1 - corpus_pack stays folder-only by decision; corpus_menu_golden needs no change (content-based discovery, corpus_menu_golden.rs:71-79) -->
- Non-functional: wording stays consistent everywhere — one phrasing,
  "an ISO 9660 or Nero NRG image" (CLI/docs) / short forms in GUI.
  No behaviour change for folder/`.iso` inputs; `dvd-player` untouched.

## Architecture

No new plumbing: pack (`job.rs`), `extract`, `trace` all call
`dvd_parser::open()`; GUI `OpenSource(path)` → same worker path.
Changes are the enumerated strings/filters below. Drag-drop: locate
the packer GUI drop handler (`dropped_files` in the gui crate); if it
forwards any path to `open()`, nothing to change — record that as
verified; only touch it if an extension check exists.

## Related Code Files

- Modify: `crates/dvd-packer-cli/src/main.rs` (source arg doc ×3,
  ~lines 21/30/45), `crates/dvd-packer-cli/src/commands/pack_args.rs`
  (~line 16)
- Modify: `crates/dvd-packer-gui/src/panels/source_bar.rs` (button
  label → "Open disc image…" per validation session 1,
  `add_filter("ISO image", &["iso","ISO"])` → rename filter to
  "ISO or NRG image" and include `"nrg","NRG"` (validation session 1:
  button label is generic, dialog filter stays explicit),
  hint text line 32, module doc line 1)
- Modify: `crates/dvd-packer-gui/src/user_messages.rs` (~line 11),
  `crates/dvd-packer-gui/src/settings_mapping.rs` (~line 60),
  `crates/dvd-packer-gui/src/automation_script.rs` (doc line ~7)
- Modify: `crates/dvd-parser/tests/corpus_consistency.rs`
  (`is_iso` → iso-or-nrg, header doc), `crates/dvd-core/tests/corpus_decode.rs`
  (~line 21 extension check)
- Verify-only: packer GUI drag-drop handler (verified in validation:
  `app.rs:163-165` forwards first dropped path, no extension check);
  `dvd-player` (no change); `corpus_pack.rs` `first_disc()` stays
  folder-only by decision (validation session 1);
  `corpus_menu_golden.rs` discovery is content-based (`open()` succeeds)
  so it picks up `.nrg` with no change (validation session 1)

## Implementation Steps

1. Grep sweep for remaining user-facing "ISO" source strings in
   `crates/dvd-packer-cli/src`, `crates/dvd-packer-gui/src`,
   `crates/dvd-player/src` — classify each: source-format text (update),
   unrelated (ffmpeg/ISO9660-internals, leave). Player should have none
   in source context; confirm, don't touch.
2. CLI help texts; rebuild, `dvd-packer-cli pack --help`, `inspect --help`
   eyeball output.
3. GUI: button/filter/hint/messages/settings-mapping/automation-doc
   strings; verify drag-drop forwarding (fix only if allowlisted).
4. Corpus tests: extension check accepts `nrg` (case-insensitive) in
   both files; rename locals (`is_iso` → `is_disc_image`) and doc lines.
5. `cargo test -p dvd-packer-cli -p dvd-parser` and
   `cargo test -p dvd-core` (corpus tests self-skip without env vars —
   assert they still skip cleanly, not error).

## Success Criteria

- [x] No user-facing string still claims only folder/ISO sources
      (grep evidence from step 1, re-run clean).
- [x] GUI native picker offers NRG files; dropping `.nrg` reaches
      `open()` (verified by code path or phase-4 script check).
- [x] Corpus discovery code accepts `.nrg`; tests skip/pass as before
      when `IDVD_CORPUS` is unset.

## Risk Assessment

- GUI has no cheap headless test for the native picker — filter change
  is 1 line + phase-4 manual/script check is the evidence; do not claim
  picker verified from unit tests.
- Corpus dir containing a non-DVD `.nrg` (e.g. the user's Multirom)
  fails corpus tests exactly like the known non-DVD `.iso` backlog item
  (`261207-1356…/backlog.md`). Accepted here; fixing skip-vs-fail for
  non-disc entries is that backlog item's scope, not this plan's.
  Note it in phase 4 docs so nobody "discovers" it as a regression.
