---
title: "Nero NRG disc image support"
description: "Pack from Nero .nrg images like .iso: pure-Rust NRG container reader in dvd-parser feeding the existing ISO 9660 backend"
status: completed
priority: P2
effort: "~2.5d"
tags: [rust, dvd, feature, disc-image]
blockedBy: []
blocks: []
created: 2026-12-12
---

# Nero NRG Disc Image Support

## Overview

Add `.nrg` (Nero Burning ROM image) as a packer source, same as `.iso` today:
`dvd-packer-cli pack|extract|inspect|trace` and the packer GUI accept an NRG
file and treat it as the disc image it wraps. No new dependency, no subprocess:
a pure-Rust NRG layer in `dvd-parser` presents the image's data track as a
disc-absolute virtual ISO 9660 image, and the existing `Iso9660Source`
backend (base-aware opening; base 0 for plain `.iso`) does the rest.

User decisions (2026-12-12, scope interview):

- Generic NRG-as-container support for DVD-Video images. The supplied sample
  file is **not** a DVD (see Evidence) and stays a clean rejection, used as a
  manual negative check.
- DAO sessions first (footer `NER5`/`DAOX` + old `NERO`/`DAOI`). TAO
  (`ETNF`/`ETN2`) images get a clear "not supported" error, not a guess.

## Evidence (sample file probed 2026-12-12)

`F:\Oxford - New English File\Pre-Intermediate\New English File Multirom (pre-int).nrg`,
631,914,226 bytes, decoded by hand (python):

- Footer `NER5` in last 12 bytes → first-chunk offset `0x25AA3660` =
  631,912,032. Chunk chain from there walks cleanly to `END!`:
  `CUEX(560) DAOX(1450) CUEX(32) DAOX(64) SINF SINF MTYP END!`
- Data region 0..631,912,032 = exactly 258,134 sectors × 2448 (2352 raw +
  96 subchannel). Two sessions: audio tracks, then one data track.
- Data-track `DAOX` entry: stored sector size 2448 (`0x0990`), index-1 file
  offset 430,676,640, end 631,912,032. Sector 0 there has the CD sync
  pattern and mode byte `0x01` (Mode 1) at +15 → payload at +16, which puts
  the ISO descriptor at track sector 16 exactly (`CD001` ×3 at sectors
  16/17/18, volume `NEF_PRE_INT`).
- Whole-file search: **no** `VIDEO_TS` (ASCII or UTF-16LE), no `VTS_`, no
  `NSR02/03` (UDF). This disc can never pack — it is a mixed-mode CD-ROM,
  the same class as the non-DVD `NEF Beginner Multi-ROM.iso` already noted
  in the ffmpeg plan's backlog. After this plan it must fail with the
  existing "no VIDEO_TS directory in the ISO 9660 tree" error, quickly.

Format facts (cross-checked against
<https://reverseengineering.wiki/index.php/Format:Nero_NRG> and
<https://old-file-viewer.bobpritchett.com/docs/cd-image-container-formats>):
no header at offset 0; raw track sectors first, then counted chunks
(4-byte id + BE u32 size + payload), then footer (`NERO`+u32 offset, v1;
`NER5`+u64 offset, v2). `DAOX` entries are 42 bytes (header 22), `DAOI`
30 bytes; stored sector sizes 2048/2336/2352/2448. Implement from these
facts only — do not port code from GPL/LGPL tools (nrg2iso, Aaru).

## Architecture

```text
.nrg file ──► dvd_parser::open()          (crates/dvd-parser/src/source/mod.rs)
                │ footer sniff at EOF (NER5 last 12B / NERO last 8B)
                ├─ no match ─► Iso9660Source (existing, unchanged)
                └─ match ─► chunk walk ─► data-track table (DAOX/DAOI)
                              │
                    NrgReader<R: Read+Seek>   virtual byte stream:
                    track payload sectors concatenated (sync/ECC/subchannel
                    stripped per sector), disc-absolute LBA base = CUEX
                    index-1 LBA (0 for single-track DVD images)
                              │
                    Iso9660Source<NrgReader<File>>  (base-aware opening)
                              │
              inspect / extract / trace / pack / GUI  (all via open())
```

Key reuse: `Iso9660Source<R>` is already generic over any seekable reader
and reads by absolute byte offsets (`iso9660_directory::read_exact_at`), so
the NRG layer only has to implement `Read + Seek` with `SeekFrom::End(0)` =
virtual size (plus a base-LBA opening mode for disc-absolute extents;
plain `.iso` keeps base 0). All four CLI commands and the GUI gain NRG
through the one `open()` dispatch — no per-command changes except
help/label text.
`dvd-player` is untouched (plays `.mkv`, not disc images).

Data-track selection: parse sessions in order; a track is a data candidate
when its `CUEX` entry has control bit `0x40` (spike confirms discriminator
against the sample: CUEX session-2 entry `41 00 ...`, track number BCD).
Try candidates in order through the ISO backend; first that opens wins.
Payload offset per stored sector size: 2048→0; 2352/2448→16 (Mode 1) or 24
(Mode 2 Form 1) decided by the mode byte at sector+15 after the sync
pattern; 2336→ per spike (subheader-only layout). Form 2 → rejected.

## Phases

| # | Phase | Status |
|---|-------|--------|
| 1 | [NRG container reader](./phase-01-start.md) | Completed |
| 2 | [NRG backend parity tests](./phase-02-nrg-backend-parity-tests.md) | Completed |
| 3 | [CLI, GUI and corpus surfaces](./phase-03-cli-gui-and-corpus-surfaces.md) | Completed |
| 4 | [Docs and end-to-end verification](./phase-04-docs-and-end-to-end-verification.md) | Completed |

## Non-goals

- Playing `.nrg` in `dvd-player`; writing/conversion tools for NRG.
- TAO (`ETNF`/`ETN2`) support; CD-ROM extras ("MultiROM" contents) as discs.
- UDF-only images (still rejected, now also inside NRG); decryption (unchanged).
- Shelling out to `nrg2iso`/`ffmpeg`, or any new crate — `deny.toml` untouched.

## Success Criteria

- [x] `dvd_parser::open()` accepts a DAO NRG wrapping a DVD-Video ISO (any
      of stored sizes 2048/2336/2352/2448) and yields the identical parse
      and VOB reads as the same disc as folder and as `.iso`.
- [x] Malformed/hostile NRG (bad footer offset, chunk/track overruns,
      no `END!`, liar counts, Form 2, audio-only, TAO-only) fails with a
      named `ParseError` — never a panic, hang, or oversized allocation.
- [x] CLI `--help`, GUI picker/drag-drop/messages, and corpus tests accept
      `.nrg` wherever they accept `.iso`.
- [ ] Real-world check: `inspect --json` identical for a DVD as `.iso` and
      as `.nrg` — not done (no real DVD NRG available/producible here; see
      Completion Log; synthetic parity + real-CD checks done instead);
      sample Multirom file rejected as "no VIDEO_TS" (manual, done).
- [x] `cargo test --workspace` green; `cargo deny check licenses` unchanged.

## Cross-Plan Dependencies

None. Pre-creation scan of unfinished plans (suite, macOS, bundled-FFmpeg —
all `blockedBy: []`): none touch the source-reader backend.
`261206-1444-interactive-dvd-to-mkv-suite` phase 02 set the in-crate
ISO-reader precedent this plan follows; it does not block on this work.

## Open Questions

- A real DVD-Video `.nrg` would be needed for the phase-04 positive manual
  check. Outcome (cook): no Nero/AnyBurn installed and no DVD corpus found
  on this machine, so the fallback applies — synthetic positive coverage +
  real-NRG negative checks, with the limitation stated in
  `docs/system-architecture.md`. Still wanted when a real DVD NRG exists.
- 2336-byte sector payload layout — resolved by the phase-01 spike:
  subheader-only, payload at +8, Form 2 detected via the submode bit.
  Implemented in parser and synthetic builder.

## Validation Log

### Session 1 — 2026-12-12
**Trigger:** User chose `/ak:plan validate` at the post-plan handoff after plan creation.
**Questions asked:** 6

#### Verification Results
- **Tier:** Standard (4 phases — Fact Checker + Contract Verifier, ~10 claims/phase sampled)
- **Claims checked:** 40
- **Verified:** 37 | **Failed:** 2 | **Unverified:** 1

Verified evidence (sample): `Iso9660Source<R>` generic + `Mutex` image
(`iso9660_source.rs:34,169`); `open()` dispatch shape (`source/mod.rs:69-77`);
`ParseError::Invalid/NotDvdSource/UdfOnlyImage` (`error.rs:34,54,60`);
CLI help strings (`dvd-packer-cli/src/main.rs:21,30,45`,
`commands/pack_args.rs:16`); GUI filter/labels
(`panels/source_bar.rs:22,25,32`, `user_messages.rs:11`,
`settings_mapping.rs:60`, `automation_script.rs:7`); corpus extension
checks (`corpus_consistency.rs:23`, `dvd-core/tests/corpus_decode.rs:21`);
`iso_with_video_ts` builder output is 2048-sector ISO bytes
(`iso_image_builder.rs:40,64-84`) so phase-2 wrapping is feasible;
docs sites (`README.md:181`, `docs/user-guide.md:145`,
`docs/system-architecture.md:30,66,87`); `.gitignore:6` `*.iso`;
`cargo deny` gate in release workflow (`.github/workflows/release.yml:26`).

Contract Verifier — all `open()`/`open_and_parse` production callers
confirmed to funnel through the one dispatch: pack
(`dvd-transcode/src/job.rs:77`), extract (`commands/extract.rs:27`),
trace (`commands/trace.rs:32`), inspect (`commands/inspect.rs:17`),
GUI (`loaded_data.rs:34` via `worker.load_disc` at `app.rs:53`).
GUI drag-drop forwards the first dropped path with no extension check
(`app.rs:163-165`) — phase-3 "verify-only" claim holds.

#### Failures
1. [Contract Verifier] Phase-4 file list omitted shipped user text:
   `site/index.html:72,94` and `packaging/windows/README.txt:4` both say
   "ISO image" (site also quotes the GUI button name).
2. [Contract Verifier] Phase-3 corpus enumeration incomplete:
   `corpus_pack.rs:27` `first_disc()` accepts only VIDEO_TS folders
   (plan silent); `corpus_menu_golden.rs:71-79` discovers discs
   content-based via `open()` and needs no change (verified).

#### Unverified
1. [Fact Checker] Phase-4 "cargo clippy per repo practice" — no clippy
   mention in `docs/*.md` or `.github/workflows/*`. Left as a
   conditional step; not a contradiction.

#### Questions & Answers

1. **[Scope]** [Verification FAILED] Phase 4 liệt kê docs cần sửa
   (README, user-guide, system-architecture, .gitignore) nhưng thiếu 2
   nơi user-facing ghi "ISO image": site/index.html:72,94 (trang web tải
   xuống, còn ghi tên nút "Open ISO image") và
   packaging/windows/README.txt:4 (file trong gói .zip/.msi Windows).
   Thêm vào phase 4 không?
   - Options: Thêm cả hai (Recommended) | Chỉ packaging README | Giữ nguyên như plan
   - **Answer:** Thêm cả hai (Recommended)

2. **[Scope]** [Verification FAILED] Corpus surfaces:
   corpus_menu_golden.rs đã discovery theo nội dung (open() succeeded)
   nên tự ăn .nrg, không cần sửa. Nhưng corpus_pack.rs:27 first_disc()
   CHỈ nhận thư mục chứa VIDEO_TS — plan không nhắc. Mở rộng
   corpus_pack cho .iso/.nrg, hay giữ folder-only như hiện tại (nó test
   resume/cancel của pack, vốn chạy được với mọi source qua job.rs)?
   - Options: Giữ folder-only (Recommended) | Mở rộng theo nội dung
   - **Answer:** Giữ folder-only (Recommended)

3. **[Tradeoffs]** Nhãn nút mở file trong GUI packer hiện là "Open ISO
   image…". Sau phase 3 nó nên ghi gì? (Lưu ý site/index.html:94 trích
   đúng tên nút này — nhãn chốt ở đây sẽ đồng bộ sang site/packaging
   nếu bạn chọn thêm ở câu 1)
   - Options: Open disc image… (Recommended) | Open ISO/NRG image… | Giữ "Open ISO image…"
   - **Answer:** Open disc image… (Recommended)

4. **[Scope]** Phạm vi sector layout: plan hỗ trợ stored size
   2048/2336/2352/2448 × Mode1/Mode2Form1. Bằng chứng thật hiện có: file
   mẫu CD của bạn (2448 Mode1) và format docs; chưa có mẫu DVD NRG thật
   nào (DVD thường 2048 Mode1). Các layout 2336/Mode2 chỉ có fixture
   tổng hợp (builder tự chế theo spec — nguy cơ circular như plan đã
   nêu). Giữ hay cắt?
   - Options: Giữ tất cả như plan (Recommended) | Cắt 2336 + Mode2 | Chỉ 2048 cho DVD
   - **Answer:** Giữ tất cả như plan (Recommended)

5. **[Assumptions]** Plan cần 1 file .nrg DVD-Video thật cho manual
   positive check ở phase 4 (inspect parity + extract parity), hiện
   chưa có. Nguồn nào?
   - Options: Phase 4 tự tạo bằng Nero/AnyBurn (Recommended) | Tôi sẽ cung cấp file .nrg DVD | Không cần file thật
   - **Answer:** Phase 4 tự tạo bằng Nero/AnyBurn (Recommended)

6. **[Architecture]** Cách nhận diện .nrg trong dvd_parser::open(): plan
   chọn sniff footer theo nội dung file (NER5/NERO ở cuối file, không
   nhìn đuôi) — mở được cả file đặt sai tên, nhất quán với
   corpus_menu_golden. Phương án đuôi file .nrg thì đơn giản hơn nhưng
   file copy/đổi tên sẽ lệch. Chốt theo nội dung hay theo đuôi?
   - Options: Sniff footer theo nội dung (Recommended) | Theo đuôi .nrg trước
   - **Answer:** Sniff footer theo nội dung (Recommended)

#### Confirmed Decisions
- Phase 4 scope += `site/index.html` + `packaging/windows/README.txt`;
  shipped text must not keep claiming ISO-only.
- `corpus_pack.rs` stays folder-only by design; `corpus_menu_golden.rs`
  needs no change (content-based discovery already).
- GUI button becomes "Open disc image…"; dialog filter still names
  ISO/NRG explicitly. Site text quoting the button follows the rename.
- All sector layouts stay in scope (2048/2336/2352/2448 × Mode1/Mode2F1)
  with phase-4 honesty clause for synthetic-only layouts.
- Real DVD `.nrg` fixture is produced during phase 4 (Nero/AnyBurn on
  the Windows dev machine); synthetic-only fallback documented if impossible.
- `open()` dispatches by footer content sniff, never by extension.

#### Action Items
- [x] Propagate decisions to phase-03 (button label, corpus notes) and
      phase-04 (site/packaging files, label sync)
- [x] Mark plan.md open-question 1 resolved (produce fixture in phase 4)

#### Impact on Phases
- Phase 1: dispatch + layout scope confirmed as written; no text change
  beyond this log.
- Phase 2: unchanged (layout scope confirmed).
- Phase 3: exact button label "Open disc image…"; add verify-only notes
  for `corpus_pack.rs` (stays folder-only) and `corpus_menu_golden.rs`
  (content-based, no change).
- Phase 4: add `site/index.html` + `packaging/windows/README.txt` to
  file list and step 1; site button quote follows the rename.

### Whole-Plan Consistency Sweep
- Files reread: plan.md, phase-01-start.md,
  phase-02-nrg-backend-parity-tests.md,
  phase-03-cli-gui-and-corpus-surfaces.md,
  phase-04-docs-and-end-to-end-verification.md
- Decision deltas checked: 6 (site/packaging scope, corpus_pack
  folder-only, button label, sector-layout scope, fixture source,
  content-sniff dispatch)
- Reconciled stale references: 1 — phase-03 filter instruction now
  renames the dialog filter to "ISO or NRG image" (matching the
  confirmed decision), not just extra extensions. "Open ISO image"
  remains only inside this log as the historical pre-change label;
  "Open ISO/NRG image…" only as a rejected option. Parser dispatch
  (content sniff, phase 1) vs corpus-test suffix discovery (phase 3)
  are different layers, both stated consistently.
- Unresolved contradictions: 0
- Note: clippy step in phase 4 remains conditional/unverified
  (no clippy in documented dev loop); not a contradiction.

## Completion Log

### Cook completion — 2026-12-12
- Phases 1–4 implemented and verified: workspace tests green (73 suites
  ok, exit 0), `cargo deny check licenses` ok, clippy clean on
  `dvd-parser` lib. Independent tester subagent PASS (nrg_source 11,
  source_backends 7, sample + TAO inspect messages, workspace log).
  Code-reviewer subagent APPROVE (no blockers); its 3 low findings
  addressed — checked volume-base arithmetic, CUEX entry cap, and the
  synthetic-only caveat in `docs/system-architecture.md`.
- Real-world manual checks: all 7 NEF `.nrg` files on this machine —
  6 DAO reach the ISO layer and fail "no VIDEO_TS directory in the ISO
  9660 tree"; the Elementary file is a real TAO (ETN2) image and fails
  with the track-at-once rejection. An independent Python NRG wrapper
  around the real Beginner Multi-ROM `.iso` gives the identical error
  as the `.iso`. GUI `--script` run opens the Pre-Intermediate NRG,
  shows the new error wording, screenshot taken, clean quit.
- Not done: positive `inspect --json` parity on a real DVD-Video NRG.
  No Nero/AnyBurn on this machine and no DVD corpus were available;
  synthetic parity (all sector layouts, v1+v2, mixed-mode) stands in,
  per the fallback above. User accepted the fallback at finalize
  (2026-12-12) and chose commit + close; plan marked completed. A real
  DVD NRG parity check remains welcome later evidence, not a blocker.
- Follow-up (2026-12-12, after completion): `NewEngF-ElemVid.iso`/`.nrg`
  were generated from the real `VIDEO_TS` (3 title sets, 3.5 GB) with an
  independent Python ISO 9660 + NRG writer. `inspect --json` is
  byte-identical (same SHA256) across folder/ISO/NRG; `extract` trees
  from folder and NRG are hash-identical (130 files); a pack of title 3
  straight from the `.nrg` validates and produces a 45.9 s MKV. The
  remaining gap is only a Nero-authored DVD NRG (docs caveat updated).
