# Code review: InterDVD full implementation (HEAD d7fd344)

## Scope
- All 9 workspace crates, tools/oracle (trace emitter only), packaging/release (sampled).
- Depth on untrusted-input paths: ISO 9660 dir records, IFO byte reader/table headers/PGC/PGCIT, PES/pack reader, PCI, SPU reassembly, SPU control + RLE, render_button_set, Matroska EBML probe, stored-zip reader, PNG decode, VM budgets/indexing, dvd-mpv-sys unsafe, ffmpeg arg building/process/cancel, resume, timeline.
- Known backlog items not re-reported.

## Gates
| Gate | Result |
|---|---|
| `cargo build --workspace` | OK |
| `cargo test --workspace` | OK: 61 suites, 202 passed, 0 failed, 0 ignored (corpus tests early-return without `IDVD_CORPUS`, as documented) |
| `cargo clippy --workspace --all-targets` | 0 warnings |
| `cargo fmt --all -- --check` | clean |
| `cargo deny check licenses` | `licenses ok`; 1 warning: `Unicode-DFS-2016` allowance unused (deny.toml:22) |

## Overall
Parser layer is solid: every count-driven allocation is pre-checked (`ensure_table_fits`, PGC share budget), offsets use checked/saturating math, PES/PCI/SPU/zip/EBML readers use `get()` and terminate. `unsafe` is confined to dvd-mpv-sys with SAFETY comments; handle/callback lifetimes are correct (boxes outlive `mpv_terminate_destroy` / `mpv_render_context_free`; render ctx holds `Arc<Mpv>`; `RenderContext` is `!Send` via `NonNull`; `mpv_wait_event` serialised). ffmpeg runs from argv only, output paths are pipeline-generated. Main risks are in resume integrity and a metadata escape gap, not memory safety.

## High

### H1. Resume state not bound to the source disc; stale segments/encodes reused
- `crates/dvd-packer-cli/src/commands/pack_args.rs:23` default `--work work` (same dir for every disc packed from one CWD). GUI: `<stem>.work` (`settings_mapping.rs:85`) collides when a different disc is saved under the same name.
- `extract/work_dir_sink.rs:98-113` `is_complete` trusts a segment JSON if its own file size matches its own record. Segment names (`<domain>-v<vob>-c<a>..<b>`) are identical across most discs (e.g. `vts1t-v1-c1..N`).
- `segment_encoder.rs:76-83` / `job_segments.rs:83-90` encode fingerprint = video settings + domain audio + filter only; no source identity, no segment content hash.
- Failure: pack disc A, then disc B from same CWD (CLI default). Disc B's colliding segments are "resumed" from A. Only guard is `disc_outputs.rs:103` per-domain C_ADT sum: usually fails loudly with a misleading "written + skipped differs from the C_ADT total" (no hint to clear the work dir); when sector totals match (same-authored series discs, re-rip of a corrected disc, identical menu VTS), output silently carries disc A's video/audio. Separately, even a freshly re-extracted segment reuses an old encode when settings match.
- Fix: write `work/source.json` (hash of all IFOs + VOB file sizes, or the VMG/VTS IFO SHA-256) on first run; on mismatch refuse with "work dir belongs to another source" (or wipe with a flag). Add the segment record's sector ranges + IFO hash to the encode fingerprint. Consider defaulting CLI `--work` to `<output>.work` like the GUI.

## Medium

### M1. ffmetadata escape misses `\r` and NUL; disc-controlled text reaches it
- `crates/dvd-transcode/src/chapters.rs:98-107` escapes `= ; # \ \n` only. ffmpeg's ffmetadata reader ends a line on unescaped `\r`, `\n` or `\0`.
- `source_title` (`track_labels.rs:94-97`) = VMG `provider_id`, 32 raw bytes from the IFO (`vmgi.rs:64-67`, only trailing NUL/space trimmed).
- Failure: provider_id `ABC\r[CHAPTER]` starts a bogus chapter section in the global block -> chapter list corrupted or mux error. (`=` is escaped, so key=value injection is blocked; tag `DVD_INTERACTIVE_FORMAT` cannot be overridden.)
- Fix: in `escape`, also escape `\r`, or better strip/replace all control chars (`ch.is_control()`) before escaping.

### M2. VM per-event work bound is ~1e9 command evaluations (UI-thread freeze on crafted file)
- `vm/interpreter.rs:17` `FLOW_BUDGET = 10_000` x `command_exec.rs:24` `LIST_BUDGET = 100_000`, plus `pgc_owned()` clones the whole PGC (commands included) every flow step (`pgc_playback.rs:23,63,140,156`).
- Failure: manifest PGC with pre-commands `Set g0=30000; Sub g0,1; if g0!=0 Goto 2; LinkPGCN <self>` -> each flow step ~60k evals, 10k steps -> ~6e8 evals before `stop()`. Runs inside `Runtime::feed` on the egui thread: several-second to tens-of-seconds hang per event; `lookahead()` (`runtime.rs:287-306`) can repeat it on a cloned VM.
- Fix: one shared per-event command budget (e.g. 1e6) decremented across all `run_commands` calls; borrow the PGC via `Arc` instead of cloning per step.

### M3. Debug-build panic on angle register values that are multiples of 256
- `crates/dvd-core/src/vm/pgc_playback.rs:77-78`: `sprm(ANGLE).max(1) as u8` then `angle - 1`. SetSTN from a GPRM (`command_exec.rs:152-160`) stores any u16 into SPRM 3; 256 -> `0u8 - 1` -> overflow panic in dev/test builds (release wraps to 255, harmless).
- Fix: `let angle = u8::try_from(sprm(ANGLE)).unwrap_or(u8::MAX).max(1);` (or clamp to 1..=9 like `change_angle`).

### M4. Parallel encode failure does not stop sibling ffmpeg runs
- `job_segments.rs:98-139`: on error only `failed` is set; in-flight encodes on other workers run to completion (minutes for a feature) before the error surfaces; the shared `CancelToken` is not fired.
- Fix: derive a child cancel token per job; trigger it when the first worker fails.

## Low
- L1. `ffmpeg_process.rs:64`: `try_wait` error returns without `kill()`/`wait()`; child and reader threads leak. Kill before returning.
- L2. Play-through prediction (`runtime.rs:275-306`, `cell_clock.rs:105-135`) runs `CellEnd` on a cloned VM at arm time; counter-mode GPRMs / nav timer / time-dependent state can change before the real end, so mpv already decoded into the predicted next cell before the real VM seeks elsewhere -> up to one frame of a neighbouring range (success criterion 3). Corpus never hits it. Option: re-run lookahead on each `advance_time` tick that changes a counter GPRM, or disarm play-through when any GPRM is in counter mode.
- L3. `gl_context.rs:65` renders video into hard-coded FBO 0 while `backdrop_blur.rs:114` reads the current `DRAW_FRAMEBUFFER_BINDING`; query the binding in the video callback too so both target the same framebuffer if eframe ever paints off-screen.
- L4. Player never calls `dvd_core::manifest::validate` on the untrusted manifest (`container/interactive_bundle.rs:97-109`); safety rests on per-site `get()` checks (all sampled sites are safe). Silent misbehaviour remains, e.g. `registers.rs:149-151` `u16::from(button) << 10` truncates for button > 63 from a crafted button set. Recommend running `validate` (cheap) and falling back to plain playback on error.
- L5. `matroska_mux.rs:1` code comment carries a plan label ("spike B") against the no-plan-IDs-in-code rule.
- L6. `deny.toml:22` unused `Unicode-DFS-2016` allowance (deny warning); drop it.
- L7. `matroska_probe.rs:104`: EBML header whose size runs past EOF yields `Err` -> "Cannot read container metadata" fallback notice instead of `Plain` for a non-Matroska/truncated file; cosmetic.

## Checks with no finding
- ISO 9660 (`iso9660_directory.rs`, `iso9660_source.rs`): record length/name bounds, 4 MiB dir cap, extent-in-image check, multi-extent join, progress on zero-length padding.
- IFO: `ByteReader` checked arithmetic, `ensure_table_fits` before allocations, PGCIT share budget, offsets validated vs table end.
- PES/NAV/PCI (`pack_reader.rs`, `pci.rs`): all `get()`-based; button table bounded by 36/groups.
- SPU (`spu_unit.rs`, `rle_decode.rs`, `decoded_spu.rs`, `render_button_set.rs`, `palette.rs`): sequence chain capped (64, `next <= at` break), RLE always advances, output clipped to frame, palette index masked.
- Player container: EBML child sizes must fit parent, string cap 64 KiB, child caps, SeekHead revisit set capped at 16; zip CRC check, entries bounded; PNG side cap 4096 + 80 MiB decode limit + 256 Mi total pixels; manifest cap 64 MiB.
- VOB set reads: zero-size parts skipped, sector loop terminates (`checked_add`).
- dvd-mpv-sys: lifetimes, drop order, threading of wakeup/update callbacks (callbacks only `request_repaint`; no mpv calls inside egui lock closures found), C string ownership (`mpv_free` once), GL state (blur restores FBO; egui re-prepares state after callbacks).
- ffmpeg: argv only, `-nostdin`, generated relative paths, ffconcat entries generated (no quotes possible), output made absolute, cancel kills + waits.
- Timeline: ms rounding consistent between placement, ffconcat `duration`, and `measure_cells`; keyframe tolerance 1.5 ms both sides.
- Contracts: manifest `FORMAT_VERSION = "1.1"` matches docs/manifest-format.md fields; trace JSONL keys/order and domain names match `tools/oracle/src/oracle_trace.c`; CLI flags in README/user-guide all exist (`pack`, `extract`, `trace`, `inspect`, player options).
- Conventions: thiserror in libs, anyhow only in the three binaries; `unsafe_code = "deny"` workspace-wide, only dvd-mpv-sys allows it; oracle GPL, outside workspace, build/vendor gitignored; Windows package ships LGPL texts, no ffmpeg.

## Plan follow-ups (no plan edits made)
- All 8 phases marked done; plan Success Criteria checkboxes (plan.md:89-94) are all unchecked. `cargo deny check licenses` criterion is met now; trace parity met on the single corpus disc only; angle and VLC/mpv A/V criteria remain unverified per backlog. Lead should tick/annotate accordingly.
- H1 and M1 should be fixed before any release; M2-M4 before wider testing.

## Unresolved questions
- Is a shared CLI default `--work work` intentional (convenience) or should it follow the GUI's `<output>.work`?
- Should the player validate manifests strictly (fallback to plain) or stay lenient for forward-compatible minor versions?
