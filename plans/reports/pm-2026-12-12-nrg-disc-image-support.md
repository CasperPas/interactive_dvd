# PM status: Nero NRG disc image support (2026-12-12 cook)

Plan: `plans/261212-0452-nrg-disc-image-support/plan.md` — phases 1–4
completed; plan completed after user accepted the synthetic-only
fallback for the real-DVD check at finalize (2026-12-12).

| Phase | Result |
|---|---|
| 1 NRG container reader | Done. Footer sniff, bounded chunk walk, DAO/TAO table, `NrgReader` disc-absolute virtual stream, `open()` dispatch. Deviation found by real-file smoke test: ISO extents are disc-absolute, fixed via CUEX base LBA. |
| 2 Parity + robustness tests | Done. 11 tests: all sector layouts, mixed-mode behind audio, v1 footer, content sniff, odd-offset reads, 10+ malformed/hostile negatives. |
| 3 CLI/GUI/corpus surfaces | Done. Help texts, GUI "Open disc image…" + ISO-or-NRG filter, messages, corpus suffix checks. `corpus_pack` stays folder-only (decided); `corpus_menu_golden` already content-based. |
| 4 Docs + E2E | Done with fallback. Docs/site/packaging updated; workspace tests green; deny ok; real-file negatives + GUI script check done. Real DVD NRG positive check impossible on this machine (no Nero/AnyBurn, no DVD corpus) — synthetic parity stands in, limitation stated in `docs/system-architecture.md`. |

Gates: tester subagent PASS (independent reruns); code-reviewer
subagent APPROVE, 3 low findings fixed (checked base arithmetic,
CUEX cap, docs caveat). `cargo clippy -p dvd-parser --lib` clean.

## Unresolved questions

- (Resolved at finalize 2026-12-12) User accepted synthetic-only
  positive evidence and chose commit + close plan.
- Later, when a real DVD-Video `.nrg` exists: run the inspect/extract
  parity check and record it; not a blocker for this feature.
