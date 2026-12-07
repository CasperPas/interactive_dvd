# Phase 3: Package (.dmg)

**Goal:** a `.dmg` made on this Mac whose apps run without Homebrew.

## Files
`packaging/macos/make-macos-dmg.sh`, `.github/workflows/release.yml` (only if the script's interface changes).

## Steps
1. Add a `single SLICE OUT_DIR` mode that makes `InterDVD-<version>-macos-<arch>.dmg` from one slice,
   sharing the layout/sign/image code with `merge` (no copy). Keep `slice` and `merge` working.
2. Fix what breaks. Look for: `deps_of` drops `@rpath/` dependencies, so a needed library may not be
   collected; two references to one library under different names (symlink vs. versioned name); bash 3.2
   (the macOS default) with `set -u` and empty arrays; `codesign --deep` order.
3. `LSMinimumSystemVersion` says 11.0, but Homebrew bottles target the Mac they were made for. Take the
   major version of the highest `minos` of the bundled files (`vtool -show-build`): the exact value (27.2)
   kept the player from opening on macOS 27.0.1.
4. App icons: make an `.icns` from `packaging/icons/interdvd.svg` if the Mac's own tools can.
5. `cargo install cargo-about --locked --features cli` for the notices; `cargo install cargo-deny --locked`,
   then `cargo deny check licenses`. List the licence of each bundled dylib; report any GPL one.

## Done when
`codesign --verify --deep --strict` passes for both apps. `otool -L` on every bundled file shows only
`/usr/lib`, `/System` and `@rpath`. From the mounted image the player plays the packed file with a bare
environment (`env -i HOME=$HOME PATH=/usr/bin:/bin`), and `vmmap` of the running player shows no
`/opt/homebrew` or build-tree library. No ffmpeg program inside. shellcheck clean if available.
