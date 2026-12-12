---
title: Real-disc NRG parity check
date: 2026-12-12
summary: Generated ElemVid ISO/NRG from real VIDEO_TS; inspect/extract parity and full pack from NRG pass
---

# Real-disc NRG parity check

## What happened

Follow-up to the NRG completion journal: created
`NewEngF-ElemVid.iso` and `.nrg` (DAO, cooked 2048, 150-sector pregap)
from the real ELEMENTARY `VIDEO_TS` (3 title sets, 3.5 GB) using an
independent Python ISO 9660 + NRG writer, placed beside the source.

Parity results: `inspect --json` byte-identical across folder/ISO/NRG
(same SHA256); `extract` output trees hash-identical between folder
and NRG (130 files); `pack` of title 3 directly from the `.nrg`
succeeds with all read-back checks (45.9 s, 6.0 MB MKV).

## Decision

The synthetic-only caveat is narrowed: the positive path is now
covered against a real DVD payload through an independently written
NRG container. Still untested: a Nero-authored DVD NRG. Docs caveat
in `docs/system-architecture.md` updated accordingly.

## Next steps

- When a Nero-authored DVD `.nrg` is available, repeat the inspect
  parity; otherwise nothing outstanding for this feature.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
