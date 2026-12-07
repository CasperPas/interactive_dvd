# macOS build: steps on the Apple Silicon Mac

Makes `dist/InterDVD-0.2.0-macos-arm64.dmg`: the player, the packer app and the command-line packer, with
libmpv and FFmpeg 9.1 inside. Run every command from the repository root in Terminal, one step at a time.
A step that does not match its expected output: stop, keep the output, and send it back (see "When a step fails").

Nothing here has run on a Mac yet. The commands are checked by reading only; the FFmpeg build and the
`.dmg` script are the parts most likely to need a fix.

## 0. Get the code

The branch exists on the Windows PC. It must be pushed first (done from the PC, not by these steps):

```sh
git fetch origin && git switch feat/bundled-lgpl-ffmpeg && git pull
git log --oneline -5   # must list: fix(packer): resume old packs and tighten encoder options
```

## 1. Tools (once)

Expected: Xcode command line tools (`xcode-select -p` prints a path), Rust (`cargo --version`) and Homebrew
(`brew --version`). Then:

```sh
xcode-select --install          # only if xcode-select -p printed nothing
brew install cmake ninja nasm pkg-config gnupg meson libass dav1d bash
python3 -m pip install jinja2   # if pip refuses (externally managed Python): add --break-system-packages
cargo install cargo-about --locked --features cli   # step 6 needs it (license notices); about 5 minutes
```

The scripts also use tools the command line tools and macOS provide: `git`, `perl`, `curl`, `make`, `tar`, `strings`,
`otool`, `install_name_tool`, `vtool`, `lipo`, `codesign`, `hdiutil`, `sips`, `iconutil`, `plutil`.

The FFmpeg build uses `gpg` to check FFmpeg's release signature: it must print
`FFmpeg 9.1: PGP signature good` during step 4. `bash --version` on the Mac may be an older 3.2: run the
scripts with `bash` from Homebrew (`/opt/homebrew/bin/bash`) if a step reports a bash syntax error.

## 2. Test the code

```sh
cargo test --workspace
```

Expected last lines: `test result: ok.` and no `FAILED`. The count is 322 passed (the Windows count; the
Mac count may differ slightly by platform-specific tests).

## 3. libmpv (skip if `$HOME/libmpv/lib/libmpv.2.dylib` exists and `tools/make-lgpl-libmpv.sh` has not changed)

```sh
bash tools/make-lgpl-libmpv.sh "$HOME/libmpv"
```

Expected: it builds for several minutes and ends without an error. Check: `ls "$HOME/libmpv/lib/libmpv.2.dylib"`.

## 4. FFmpeg 9.1 (about 30 minutes or more; not timed)

```sh
bash tools/make-lgpl-ffmpeg.sh native "$HOME/idvd-ffmpeg"
```

Expected: the checker's last line is `PASS: ... (macos)`, and the script's last line is
`bundle: /Users/<you>/idvd-ffmpeg`. A `FAILED` line means stop. Check on its own:

```sh
bash tools/check-lgpl-ffmpeg.sh --platform macos "$HOME/idvd-ffmpeg/bin"
"$HOME/idvd-ffmpeg/bin/ffmpeg" -hide_banner -buildconf | grep -E -- '--enable-(gpl|nonfree|version3)' || echo "no forbidden flag"
```

Expected: the last line of the first command is `PASS:`; the second prints `no forbidden flag`.

## 5. Make the slice (this Mac's architecture)

```sh
bash packaging/macos/make-macos-dmg.sh slice "$HOME/libmpv" "$HOME/idvd-ffmpeg" dist/slice-arm64
```

Expected: the build of the three programs runs, and the last line is `slice arm64 -> .../dist/slice-arm64`.
Check: `ls dist/slice-arm64/ffmpeg/bin dist/slice-arm64/ffmpeg/lib` lists `ffmpeg`, `ffprobe` and `libav*`/`libsw*`
files with version numbers (for example `libavcodec.63.dylib`).

## 6. Make the .dmg

```sh
bash packaging/macos/make-macos-dmg.sh single dist/slice-arm64 dist
```

Expected: the last line is `dmg: dist/InterDVD-0.2.0-macos-arm64.dmg`. Signing prints nothing when it works.

## 7. Check the package

```sh
hdiutil attach dist/InterDVD-0.2.0-macos-arm64.dmg
APP="/Volumes/InterDVD 0.2.0"
codesign --verify --deep --strict "$APP/InterDVD Player.app" && echo "player signature ok"
codesign --verify --deep --strict "$APP/InterDVD Packer.app" && echo "packer signature ok"
codesign --verify --strict "$APP/Command line/dvd-packer-cli" && echo "cli signature ok"
"$APP/InterDVD Packer.app/Contents/Helpers/ffmpeg/bin/ffmpeg" -version | head -1      # expect: ffmpeg version 9.1
plutil -extract LSMinimumSystemVersion raw "$APP/InterDVD Packer.app/Contents/Info.plist"   # expect: 11.0
otool -L "$APP/InterDVD Packer.app/Contents/Helpers/ffmpeg/bin/ffmpeg" | tail -n +2 | grep -v -e '@rpath' -e '/usr/lib/' -e '/System/' || echo "only @rpath and system libraries"
```

Expected: the three `ok` lines, `ffmpeg version 9.1`, `11.0`, and `only @rpath and system libraries`.

Then, with Homebrew's ffmpeg out of the way (`brew unlink ffmpeg`; put it back afterwards with `brew link ffmpeg`):

1. Open `InterDVD Packer.app` from Finder. The ffmpeg row says `9.1 ... included` and its hover text says
   `Uses FFmpeg under the LGPL 2.1`. Its icon is the packer's own.
2. Open `InterDVD Player.app`: its icon is the player's own, the window shows, and a `.mkv` opens (the player
   also opens a packed file from Finder when it is the chosen app).
3. The command-line packer, with no ffmpeg on `PATH` (`env PATH=/usr/bin:/bin "$APP/Command line/dvd-packer-cli" pack --list-encoders`):
   the list shows `svt-av1` as usable and the `hevc-videotoolbox` and `h264-videotoolbox` rows with either `8-bit, 10-bit`
   or the reason they are not usable.
4. Pack title 1 of a disc with the command line. Use any VIDEO_TS folder you have; leave out other titles with
   `--skip-title N` (one per title) to keep it short:

   ```sh
   "$APP/Command line/dvd-packer-cli" pack "/path/to/VIDEO_TS" -o "$HOME/Movies/test-svt.mkv" --video-codec svt-av1 --skip-title 2
   "$APP/Command line/dvd-packer-cli" pack "/path/to/VIDEO_TS" -o "$HOME/Movies/test-hevc-vt.mkv" --video-codec hevc-videotoolbox --skip-title 2
   ```

   Expected: the output names `ffmpeg 9.1 at .../Command line/ffmpeg/bin/ffmpeg`, the second line ends with
   `packed ...mkv`, and every check line says `ok:`.
5. Start the same pack from the packer window (Start pack) and let it finish.
6. Open both `.mkv` files in the player: the menus work and the video plays.
7. Cancel a pack in the window, then Resume it; the second run ends with `packed` and does not re-encode the
   finished segments. Start a pack in the terminal and press Ctrl-C: then `pgrep -fl ffmpeg` prints nothing.
8. `hdiutil detach "$APP"`.

## When a step fails

- Step 1 `brew install` fails for one formula: install that formula alone, then repeat the step.
- Clean retry of step 3 (libmpv): `rm -rf "$HOME/libmpv" "$HOME/libmpv-src"`, then step 3 again.
- Clean retry of step 4 (FFmpeg): `IDVD_FFMPEG_FRESH=1 bash tools/make-lgpl-ffmpeg.sh native "$HOME/idvd-ffmpeg"`
  removes the build folder `$HOME/ffmpeg-build-native` and the old install first. Or delete `$HOME/idvd-ffmpeg` and
  `$HOME/ffmpeg-build-native` by hand. `$HOME/ffmpeg-downloads` (the hash-checked sources) may stay. A changed script or
  pin rebuilds by itself, so a fix to the script needs no deletion; a rerun of the same command is enough.
- Step 5 or 6 (the `.dmg`): rerun the same command; the slice folder is replaced each time.
- Step 3 or 4 fails in configure with `not found` or `pkg-config`: the message names the missing tool or
  library. Install it with Homebrew, then rerun the same command (finished parts are kept).
- Step 4 `signature does not verify` or `signing key ... is not`: stop. Do not change the pins or skip the check.
- Step 4 ends `FFmpeg configured as GPL, nonfree or version 3; refusing`: stop; send the output.
- Step 4 check prints `FAIL:` lines: stop; send the output. Do not use the bundle.
- Step 5 `cannot find ... (needed by ...)`: libmpv is missing a library. Rebuild step 3 (delete `$HOME/libmpv` first).
- Step 5 `loads /opt/homebrew/...` or `searches /opt/...` (from `check_package_links`): a library of the
  FFmpeg build comes from Homebrew. Send the message and `otool -L` of that file.
- Step 5 `an ffmpeg program outside the bundled folders`: a file was copied to the wrong folder. Send the message.
- Step 6 `codesign` error: send the complete message; do not run with `--force` on the apps by hand.
- Step 7 fails to launch with "cannot be opened" or "is damaged": this is the unsigned-app block. Use System
  Settings > Privacy & Security > Open Anyway; for a test build only, `xattr -dr com.apple.quarantine <app>`.
- Any output line with `error:` from a script: stop and send the whole output.

## Open questions for the next session

- The Intel slice and the universal `.dmg` need an Intel Mac (`make-macos-dmg.sh slice` on it, then `merge`).
- The FFmpeg bundle is built for macOS 11.0 (`MACOSX_DEPLOYMENT_TARGET` default in `tools/make-lgpl-ffmpeg.sh`),
  so `LSMinimumSystemVersion` of the packer is 11.0 on both slices. Rust's default for Intel is lower.
- Hardware encoders (VideoToolbox H.264 and HEVC) are listed by detection but not yet tried on a Mac.
