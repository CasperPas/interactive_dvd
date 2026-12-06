# Backlog

Open issues and unverified items, appended as phases run.

## Source reader and IFO parser (added 2026-12-06)

- **Reference-tool cross-check incomplete.** No `lsdvd`, no ffmpeg `dvdvideo` demuxer in the local build; running a downloaded HandBrakeCLI was refused by the permission system. Only checked: VTS_01 title duration 19.633 s (IFO) vs 19.616 s (ffprobe on `VTS_01_1.VOB`); VTS_02 title 1 1:46:31.5 (IFO) vs 1:46:37.9 (ffprobe on concatenated `VTS_02_1..5.VOB`, which spans cell discontinuities, so approximate). The 16-title / chapter counts (1, 37, then 5 x 14) are not independently confirmed. Action: confirm with lsdvd, HandBrakeCLI `--scan -t 0`, or VLC's title list once a tool is allowed; libdvdnav oracle (phase 3) also covers this.
- **Single-disc corpus.** Only one disc (2 VTS, no angles, no PTL_MAIT edge cases, no multi-extent ISO files) exercised the parser; multi-angle and multi-VTS-with-different-audio discs still needed (see plan open question 1).
- **Strict validation means BUP-or-fail.** Table end addresses past the file, reversed C_ADT ranges, PGC sub-tables with entries but zero offsets and over-limit stream counts reject the IFO (then the BUP). Real discs with sloppy but harmless headers may need a tolerate-and-warn path; revisit on the first such disc.
- **Not parsed:** VMG text data (TXTDT_MG), audio multichannel extension records (VTSI_MAT 0x318), karaoke/surround app info byte. Not needed by phases 3 and 4 as planned.
- **Folder source opens the file on every read.** Fine for IFOs and occasional sector reads; phase 4 pack-by-pack walking may want a cached handle.
