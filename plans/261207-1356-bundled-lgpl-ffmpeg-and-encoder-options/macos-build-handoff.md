# macOS build: to do on the Mac

**Status: not ready.** The packaging step (phase 3) must first put FFmpeg into the `.dmg` script. That phase
finalises the commands below and removes this line.

Requested by the user on 2026-12-07: ship a Windows and a macOS build. Windows is built on the PC; macOS is
built later, by the user, on the Apple Silicon Mac.

## 1. Get the code

The branch `feat/bundled-lgpl-ffmpeg` exists only on the Windows PC until it is pushed.

```sh
git fetch origin && git switch feat/bundled-lgpl-ffmpeg && git pull
```

## 2. Install the tools (once)

Xcode command line tools, Rust and Homebrew, then:

```sh
brew install bash meson ninja cmake nasm pkg-config libass dav1d
python3 -m pip install jinja2
```

## 3. Build

Use Homebrew's `bash`, not the old one in macOS.

```sh
cargo test --workspace
bash tools/make-lgpl-libmpv.sh "$HOME/libmpv"               # skip if it is there and the script has not changed
bash tools/make-lgpl-ffmpeg.sh native "$HOME/idvd-ffmpeg"   # new: FFmpeg 9.1 for the packer
bash packaging/macos/make-macos-dmg.sh slice "$HOME/libmpv" dist/slice-arm64     # phase 3: add the FFmpeg folder
bash packaging/macos/make-macos-dmg.sh single dist/slice-arm64 dist
```

Result: `dist/InterDVD-<version>-macos-arm64.dmg`.

## 4. Check

Hide Homebrew's ffmpeg first (`brew unlink ffmpeg`; afterwards `brew link ffmpeg`), or the test proves nothing.

- [ ] The FFmpeg check script passes: no gpl, nonfree or version3
- [ ] Both apps show their own icon in Finder and in the Dock, also while running
- [ ] The packer started from Finder says the ffmpeg is the included one, and packs a disc
- [ ] `Command line/dvd-packer-cli` packs a disc too, and Ctrl-C leaves no ffmpeg running
- [ ] The encoder list offers HEVC and H.264 VideoToolbox, and a pack with each one plays with its menus
- [ ] Cancel, then Resume works
- [ ] `codesign --verify --deep --strict` passes for both apps
- [ ] The player plays the packed file

## Never run on a Mac so far

- `tools/make-lgpl-ffmpeg.sh native`
- FFmpeg inside the app, and its signing
- Making the `.icns` files from the new icons, and keeping the Dock icon while the app runs
- VideoToolbox through the new encoder detection

Intel Macs and the universal `.dmg` need an Intel Mac as well.
