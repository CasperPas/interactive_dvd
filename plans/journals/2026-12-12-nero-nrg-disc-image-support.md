---
title: Nero NRG disc image support
date: 2026-12-12
summary: NRG DAO packer source in dvd-parser; disc-absolute LBA fix from real-file smoke test; synthetic-positive fallback documented
---

# Nero NRG disc image support

## What happened

Implemented Nero NRG (DAO) disc-image support for the packer:
pure-Rust footer/chunk walk + `NrgReader` in `dvd-parser`, feeding the
existing ISO 9660 backend. `dvd_parser::open()` sniffs the NRG footer
by content; CLI inspect/extract/trace/pack and the packer GUI accept
`.nrg` like `.iso` (GUI button renamed "Open disc image…").

Key find from the first real-file smoke test: ISO extents on the
user's mixed-mode CD are disc-absolute LBAs (root extent 187051), not
data-track-relative as first assumed. Fixed by presenting a
disc-absolute virtual stream (base = CUEX index-1 LBA) and a base-aware
`Iso9660Source` opening; plain `.iso` keeps base 0 unchanged.

Verification: workspace tests green (73 suites), `cargo deny` ok,
clippy clean on dvd-parser, independent tester PASS, code-reviewer
APPROVE (3 low findings fixed). All 7 real NEF `.nrg` files on the dev
machine behave correctly: 6 DAO reach the ISO layer and fail
"no VIDEO_TS"; the Elementary file is a real TAO/ETN2 image and gets
the track-at-once rejection. GUI `--script` run + screenshot confirm
the new wording and button.

## Decision

- DAO only; TAO rejected with a clear error (user decision, validated).
- No new crate, no subprocess: format implemented from published facts
  + decoded sample, no GPL/LGPL code ported.
- Positive real-DVD NRG check could not be produced (no Nero/AnyBurn,
  no DVD corpus on this machine); synthetic parity in every sector
  layout stands in, limitation documented in
  `docs/system-architecture.md`. Plan stays in-progress pending user
  acceptance of that fallback.

## Next steps

- User decides: accept fallback + commit, or supply/produce a real
  DVD-Video `.nrg` for the end-to-end parity check first.
- When a real DVD NRG exists: `inspect --json` parity vs the same disc
  as `.iso`, plus one `extract` byte comparison.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
