# Backlog

Open issues and unverified items, appended as phases run.

## Source reader and IFO parser (added 2026-12-06)

- **Reference-tool cross-check incomplete.** No `lsdvd`, no ffmpeg `dvdvideo` demuxer in the local build; running a downloaded HandBrakeCLI was refused by the permission system. Only checked: VTS_01 title duration 19.633 s (IFO) vs 19.616 s (ffprobe on `VTS_01_1.VOB`); VTS_02 title 1 1:46:31.5 (IFO) vs 1:46:37.9 (ffprobe on concatenated `VTS_02_1..5.VOB`, which spans cell discontinuities, so approximate). The 16-title / chapter counts (1, 37, then 5 x 14) are not independently confirmed. Action: confirm with lsdvd, HandBrakeCLI `--scan -t 0`, or VLC's title list once a tool is allowed; libdvdnav oracle (phase 3) also covers this.
- **Single-disc corpus.** Only one disc (2 VTS, no angles, no PTL_MAIT edge cases, no multi-extent ISO files) exercised the parser; multi-angle and multi-VTS-with-different-audio discs still needed (see plan open question 1).
- **Strict validation means BUP-or-fail.** Table end addresses past the file, reversed C_ADT ranges, PGC sub-tables with entries but zero offsets and over-limit stream counts reject the IFO (then the BUP). Real discs with sloppy but harmless headers may need a tolerate-and-warn path; revisit on the first such disc.
- **Not parsed:** VMG text data (TXTDT_MG), audio multichannel extension records (VTSI_MAT 0x318), karaoke/surround app info byte. Not needed by phases 3 and 4 as planned.
- **Folder source opens the file on every read.** Fine for IFOs and occasional sector reads; phase 4 pack-by-pack walking may want a cached handle.

## VM decoder, interpreter and trace (added 2026-12-06)

- **Trace button sets are a stopgap.** `dvd-packer-cli trace` builds one button set per cell from the first NAV pack with highlight info (scans at most 32 VOBUs per cell); full time-ranged collection belongs to VOB walking (phase 4). Only button group 1 is used (as libdvdnav). Mid-cell button-set changes would need a runtime "button set changed" event that the interpreter does not have yet.
- **Synthetic-only coverage.** The single corpus disc has no angle blocks, random/shuffle PGCs, parental blocks, nav timers or multi-stream VTS audio; those paths are tested on hand-built manifests only. Need a richer disc before parity can cover them.
- **`wait-title` stops at the first title cell.** On the corpus that is the 19 s intro title (1 chapter), so `next_prev_chapter` exercises chapter skips only at a title end. A disc-specific scenario may be needed for parity.
- **Known divergences from libdvdnav the oracle must tolerate or the parity step must decide:** UOP masks are enforced (libdvdnav does not); nav timer (SetNVTMR) is implemented (libdvdnav ignores it); forced action is honoured; SetNVTMR reads the full 16-bit PGCN; subpicture variant chosen from SPRM 14 display mode (default 0x100 = pan-scan); LinkPTTN outside a title domain is ignored; LinkNoLink in pre/post/cell command lists falls through to the next command; random/shuffle PGCs entered at a chapter still draw their first program.
- **dvd-core depends on dvd-parser** for `build_navigation(&Disc)`; the `vm` and `trace` modules do not use parser types. Split into a feature or a separate crate if the player must not link the parser.
- **Trace line duplication.** Raw traces may contain consecutive identical lines (e.g. PlayCell then ShowButtons on the same cell); `trace::normalise` collapses them, so diff normalised traces.
