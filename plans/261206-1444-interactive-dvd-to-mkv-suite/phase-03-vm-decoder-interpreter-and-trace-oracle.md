---
title: "Phase 3: VM Decoder, Interpreter and Trace Oracle"
status: completed
priority: P1
effort: "2.5w"
dependencies: [2]
---

# Phase 3: VM Decoder, Interpreter and Trace Oracle

## Overview

Define the manifest model in `dvd-core`, decode 8-byte commands into a structured AST,
implement the navigation state machine, and prove it against libdvdnav with a trace diff.
This is the highest-fidelity-risk phase.

## Context Links

- Design sections 6 (manifest, VM rules), 7 (runtime loop), 1 (acceptance criterion 1)

## Requirements

- [x] Manifest types with `serde`, `format_version` "1.1", navigation part buildable from a parsed `Disc` alone
- [x] Every command keeps `raw` hex beside the decoded form; decode is total (unknown patterns become `Unknown { raw }`, never a panic)
- [x] Interpreter is pure and event-driven: no I/O, no clock, no mpv; same code runs in the CLI and the player
- [x] `dvd-packer-cli trace` runs a scripted input sequence and writes a JSONL trace
- [x] Dev-only oracle produces the same trace format from libdvdnav

## Architecture

```text
crates/dvd-core/src/
  manifest/
    mod.rs  pgc.rs  title.rs  button_set.rs  timeline.rs  tracks.rs
    build_navigation.rs       Disc -> Manifest (timeline left in sector units until phase 5)
  vm/
    command_ast.rs            Command, Condition, Operand, LinkKind, JumpKind, SetOp
    command_decode.rs         [u8; 8] -> Command (types 0..6, compound forms)
    registers.rs              GPRM (incl. counter mode), SPRM defaults and write rules
    state.rs                  domain, PGC, program, cell, block/angle, RSM info, still, highlight
    interpreter.rs            step(Event) -> Vec<Action>
    pgc_playback.rs           pre/post/cell commands, sequential/random/shuffle, angle block cell choice
    user_operations.rs        menu call, next/prev chapter, button nav/activate, angle/stream change, UOP checks
  trace.rs                    TraceEvent, JSONL writer, normalisation for diffing
```

```text
Event  = Start | CellEnd | StillEnd | NavTimerExpired
       | ButtonSelect(n) | ButtonActivate | Direction(Up|Down|Left|Right)
       | MenuCall(Root|Title|Audio|Subpicture|Angle|Chapter) | NextChapter | PrevChapter
       | SetAngle(n) | SetAudio(n) | SetSubpicture(n)
Action = PlayCell { cell_ref, start_offset } | Still { seconds | Infinite }
       | ShowButtons { set, selected } | HideButtons
       | SelectStreams { audio, subpicture, sub_visible } | Stop
```

Coverage required (design section 6): Set and SetSystem families, all Link sub-instructions,
JumpTT / JumpVTS_TT / JumpVTS_PTT / JumpSS / CallSS with resume, Goto / Break / Exit,
compound compare-set-link forms, RSM save/restore of SPRM 4 to 8, parental blocks (fixed
level, no UI), random/shuffle PGCs (seedable RNG so traces are reproducible), nav timer,
auto-action and forced-select/forced-action buttons, SPRM 8 highlight encoding (button
number x 1024), chapter lookup through PTT -> PGC/program -> first cell.

**Oracle** (`tools/oracle/`, outside the workspace, GPL-linked, never shipped): small
program on libdvdnav, built with MSYS2 (mingw libdvdnav/libdvdread packages), that opens the same source, applies the same input script, and logs
on each `DVDNAV_VTS_CHANGE` / `CELL_CHANGE` / `HIGHLIGHT` / `STILL_FRAME` / `STOP` event.
It skips media by seeking to the end of each cell instead of reading every block.

Trace line (both sides): `{ "domain", "vts", "pgcn", "pgn", "celln", "button", "still", "audio", "subpicture", "angle" }`.
Register values are logged by our VM only (libdvdnav has no public register getter), so
they are excluded from the diff.

Input scripts live in `tests/scenarios/*.txt`: one event per line, with `wait-cell-end` and
`wait-still` steps; a generic set (first play, root menu, activate each button, play title,
next/prev chapter, menu call and resume) plus per-disc ones.

## Related Code Files

- Create: everything under `crates/dvd-core/src/`
- Create: `crates/dvd-packer-cli/src/commands/trace.rs`
- Create: `tools/oracle/` (C or Rust + FFI, own build script, own README)
- Create: `crates/dvd-core/tests/` (decode table tests, interpreter unit tests, `scenarios/`)
- Create: `xtask` or script `tools/trace-diff` to run both sides and diff

## Implementation Steps

1. Manifest types and `build_navigation.rs`; snapshot test on fixture discs.
2. `command_decode.rs` driven by a table test: (raw bytes, expected AST) pairs covering every opcode family; add a disassembly printer and show it in `inspect`.
3. Round-trip check on the corpus: no command decodes to `Unknown`; list any that do.
4. Registers and state; then `interpreter.rs` with `pgc_playback.rs`; unit tests on small synthetic manifests (one test per command family and per link type).
5. `user_operations.rs`: menu call with RSM, resume, chapter skip, button navigation, UOP prohibition.
6. `trace` command and the scenario format.
7. Build the oracle; emit the same JSONL.
8. Trace diff on every corpus disc for every scenario; fix until equal. Record any accepted, explained difference in the scenario file.

## Todo

- [x] Manifest model and navigation builder
- [x] Command decoder with table tests and disassembler
- [x] Registers, state, interpreter, PGC playback
- [x] User operations and resume
- [x] `trace` command and scenarios
- [x] libdvdnav oracle
- [x] Trace parity on the corpus

## Success Criteria

- Zero `Unknown` commands across the corpus.
- Trace diff empty (or only documented differences) for all scenarios on all corpus discs.
- Interpreter has no dependency on I/O crates; `dvd-core` builds for the player unchanged.

## Risk Assessment

- **Oracle is hard to build under MSYS2** (the chosen toolchain). Signal: more than a day lost on it. Response: build it under WSL/Linux against the same corpus path; last resort, hand-record expected traces from VLC for the generic scenarios and tell the user parity is manually checked.
- **Corpus has no multi-angle or multi-VTS disc yet.** Angle-block cell choice and cross-VTS jumps are covered by synthetic manifests only until such discs are sourced; say so in the phase report.
<!-- Updated: Validation Session 1 - oracle on MSYS2; corpus gap -->
- **Undocumented player behaviour** (what real players do on malformed jumps, empty PGCs, missing menus). Signal: trace diverges where the spec is silent. Response: follow libdvdnav's behaviour, describe it in a comment at that code path.
- **Random/shuffle PGCs cannot match the oracle's RNG.** Response: compare only the set of cells played, not the order, for those PGCs.
- **Corpus too narrow** to exercise every command family. Signal: decode table tests pass but some families never appear in corpus traces. Response: synthetic manifest tests cover them; flag the gap in the phase report.

## Next Steps

The interpreter and manifest model feed phase 5 (manifest build) and phase 6 (player runtime).
