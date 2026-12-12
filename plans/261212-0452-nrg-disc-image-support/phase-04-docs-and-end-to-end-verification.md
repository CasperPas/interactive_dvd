---
phase: 4
title: "Docs and end-to-end verification"
status: completed
priority: P2
effort: "0.5d"
dependencies: [2, 3]
---

# Phase 4: Docs and End-to-End Verification

## Overview

Document NRG sources everywhere `.iso` is documented, then prove the
feature end-to-end on real files: the user's mixed-mode CD sample as a
negative, and a real DVD-Video `.nrg` (produced from a corpus ISO) as
the positive — `inspect` parity, `extract` byte parity, GUI open.

## Requirements

- Functional: docs state NRG (DAO) supported like ISO, UDF-only still
  rejected, TAO rejected with a clear error; `.gitignore` covers
  `*.nrg` like `*.iso`.
- Non-functional: no claim in docs beyond what was actually verified
  (synthetic vs real-world coverage named honestly, matching the
  style of existing "untested" notes in `README.md`/`docs/`).

## Architecture

Doc edits are point updates at existing `.iso` mentions — no new files.
Verification is manual commands recorded in the phase/PR notes (the
sample and any real NRG are large/copyrighted, never committed;
synthetic coverage already lives in phase 2).

## Related Code Files

- Modify: `README.md` (intro ~line 6, corpus ~line 68, inspect
  ~line 77, GUI bullet ~line 181)
- Modify: `docs/user-guide.md` (source formats / "UDF-only…" ~line 145)
- Modify: `docs/system-architecture.md` (~line 30 non-goals clarify
  NRG-container supported but UDF-only inside it still rejected;
  ~line 66 crate table; ~line 87 source-reader dataflow)
- Modify: `.gitignore` (`*.nrg` beside `*.iso`)
- Modify: `site/index.html` (lines 72/94 "ISO image" + button quote),
  `packaging/windows/README.txt` (line 4) — added by validation
  session 1 (verification failure: shipped user text omitted)
  <!-- Updated: Validation Session 1 - site/ and packaging README added to phase-4 scope -->
  <!-- Updated: Validation Session 1 - site button quote follows GUI rename to "Open disc image…" (phase 3) -->
- Reference (unchanged): `docs/design-guidelines.md`,
  `docs/manifest-format.md` (format unaffected)

## Implementation Steps

1. Grep docs AND shipped text (`site/`, `packaging/`) for
   `ISO`/`.iso` source mentions; update each site; add the one-line
   TAO/DAO scope note where source formats are listed. The
   `site/index.html` button quote must match the renamed GUI button
   "Open disc image…" (phase 3, validation session 1).
2. Automated gates: `cargo test -p dvd-parser`,
   `cargo test --workspace`, `cargo deny check licenses`
   (expect: no new crates → unchanged result), `cargo clippy` per
   repo practice if already part of the dev loop.
3. Manual negative (sample stays local): 
   `dvd-packer-cli inspect "F:\Oxford - New English File\Pre-Intermediate\New English File Multirom (pre-int).nrg"`
   → expect fast clean `NotDvdSource` "no VIDEO_TS directory in the
   ISO 9660 tree" (proves footer/chunk walk + audio-track skipping +
   ISO layer reached on a real 2448 mixed-mode file; record output).
4. Manual positive: create a DVD NRG from a corpus DVD ISO with
   Nero/AnyBurn on this Windows machine (into `IDVD_CORPUS` scratch,
   git-ignored) → `inspect disc.iso --json` vs `inspect disc.nrg --json`
   identical; `extract` both → segment bytes + `source.json` equal
   (hash compare); if a short disc is at hand, one `pack` from the
   `.nrg` to a scratch `.mkv`. If no tool can produce a DVD NRG here,
   stop and record that — ship synthetic-only with the limitation
   written into `docs/system-architecture.md`, don't fake step 4.
5. GUI check: open the step-4 `.nrg` (button/filter and/or drop) via
   `--script` automation or manually on Windows; badge matches the
   `.iso` open. Dropping the sample `.nrg` shows the readable-disc
   error text (phase 3 strings), not a crash.
6. Corpus run if `IDVD_CORPUS` available with the step-4 file inside:
   `cargo test -p dvd-parser --test corpus_consistency` passes with
   the `.nrg` discovered (keep non-DVD `.nrg` out of that dir — known
   backlog behaviour, phase 3 risk note).

## Success Criteria

- [x] Docs/grep: no site still implies ISO-only sources; TAO/UDF-only
      limits stated where formats are listed.
- [x] `cargo test --workspace` green; `cargo deny` result unchanged.
- [x] Step 3 negative output recorded (clean `NotDvdSource`).
- [x] Step 4 parity recorded — or its impossibility recorded and the
      synthetic-only limitation documented instead of claimed away.
- [x] GUI opens `.nrg` (step 5 evidence: script log or screenshot).

## Risk Assessment

- Real Nero DVD NRG may store sectors at 2048 only — then 2352/2448
  layouts rest on synthetic + sample-CD evidence. Acceptable if stated;
  the layouts share one code path (payload offset arithmetic), so risk
  is bounded, but docs must not overclaim "tested with Nero DVD images"
  unless step 4 happened.
- Producing the test NRG with a converter that itself writes TAO or
  nonstandard chunks → step 4 fails for tool reasons, not parser bugs.
  Response: try a DAO-writing tool/setting; if all produce TAO, that is
  a finding for the open-questions list (TAO support demand), recorded
  in `plan.md`, not silently worked around.
