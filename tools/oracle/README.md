# dvd-trace-oracle (dev only)

A small C program on libdvdnav that replays the navigation scenarios of
`dvd-packer-cli trace` and writes the same JSONL trace, so InterDVD's VM can be
diffed against a reference player. `tools/trace-diff.py` runs both sides.

**Licence: GPL, dev only, never shipped.** The program links libdvdnav and
libdvdread (GPL-2.0-or-later) and compiles against libdvdnav's private headers,
so the built binary is a GPL work. It is not a Cargo workspace member, no crate
depends on it, and no libdvdnav code is copied into InterDVD's crates. The
sources in `src/` are InterDVD's own (Apache-2.0) and contain no libdvdnav code;
the private headers are downloaded at build time into `vendor/` (git-ignored).
Build output goes to `build/` (git-ignored).

## Prerequisites (Windows, MSYS2)

1. MSYS2, for example `scoop install msys2` (then run it once to finish setup).
2. In an MSYS2 **UCRT64** shell:

   ```sh
   pacman -S --needed mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-pkgconf \
     mingw-w64-ucrt-x86_64-libdvdnav mingw-w64-ucrt-x86_64-libdvdread
   ```

   The oracle is pinned to **libdvdnav 7.0.0** (the version these packages
   install at the time of writing); the build stops if another version is
   installed, because it reads libdvdnav's internal state.
3. `curl`, `tar`, `sha256sum` (part of the MSYS2 base system).

Linux works the same with the distribution's libdvdnav 7.0.0 development
packages, `gcc` and `pkg-config`.

## Build

From an MSYS2 UCRT64 shell at the repository root:

```sh
bash tools/oracle/build.sh
```

The script checks the installed libdvdnav version, downloads the matching
source release once into `tools/oracle/vendor/` (SHA-256 verified) for its
private headers, and compiles `tools/oracle/build/dvd-trace-oracle(.exe)`.

## Run

The binary needs the UCRT64 DLLs on `PATH` (for example
`%USERPROFILE%\scoop\apps\msys2\current\ucrt64\bin`).

```sh
dvd-trace-oracle <SOURCE> --out <DIR> <SCENARIO.txt>...   # one <label>.jsonl per run
dvd-trace-oracle <SOURCE> --titles                        # title / chapter / angle counts
```

`<SOURCE>` is a folder holding `VIDEO_TS` or an ISO image. libdvdread first
tries to open the path as a device and logs that failure; this is harmless.

Usually you run the parity check instead (repository root):

```sh
python tools/trace-diff.py <SOURCE> [SCENARIO.txt | DIR]... [--out DIR] [--oracle EXE]
```

## How it replays a scenario

- `start` opens a fresh `dvdnav_t`; every step maps to the libdvdnav call named
  in the `dvd_core::trace` module docs. Inputs prohibited by the PGC's UOP mask
  are skipped (InterDVD's VM ignores them; libdvdnav does not check).
- Media is skipped: when a cell starts, its NAV packs are read VOBU by VOBU
  (data blocks skipped) until one carries highlight information or 32 VOBUs
  were read, the rule `dvd-packer-cli trace` uses for button sets. The cell
  then counts as playing until `wait-cell-end` marks the current VOBU as the
  cell's last one and lets libdvdnav move on.
- A line is written on each `VTS_CHANGE`, `CELL_CHANGE`, `HIGHLIGHT`,
  `STILL_FRAME` and `STOP` event. Domain, VTS, PGC, program, cell and SPRMs are
  read from libdvdnav's VM state; audio and subpicture come from
  `dvdnav_get_active_audio_stream` / `dvdnav_get_active_spu_stream`.
- `nav-timer` does nothing: libdvdnav has no navigation timer.
