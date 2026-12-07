# Deployment Guide: InterDVD packages

How the download-and-run packages are made. InterDVD has no server side, no auto-update and no
network access; deployment means producing the packages and publishing them as release files.

| OS | Package | Status |
|---|---|---|
| Windows x86_64 | `InterDVD-<version>-windows-x86_64.zip` (portable), `.msi` (per-user install) | Made and run on Windows 11 |
| macOS universal (arm64 + x86_64) | `InterDVD-<version>-macos-universal.dmg` | Scripts written and statically checked; not yet run on a Mac |
| Linux x86_64 | `InterDVD-<version>-linux-x86_64.AppImage` | Scripts written and statically checked; published labelled unverified |

Every package contains `dvd-player`, `dvd-packer-gui`, `dvd-packer-cli`, an LGPL libmpv as a separate
shared library, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES.html` and a libmpv licence folder (`LGPL-2.1.txt`,
`LGPL-3.0.txt`, `GPL-3.0.txt`, `SOURCE.txt`). No package contains ffmpeg; the scripts stop if one does.

## Licence gate

`cargo deny check licenses` must pass before any package is made (allow list in `deny.toml`: permissive
licences only; any GPL/LGPL/AGPL crate fails). The release workflow runs it as the first job.

## Third-party notices

`THIRD-PARTY-NOTICES.html` is generated from cargo metadata by
[cargo-about](https://github.com/EmbarkStudios/cargo-about) with `packaging/third-party-notices/about.toml`
(accepted licences, target platforms) and the `about.hbs` template. The package scripts run it; by hand:

```sh
cargo install cargo-about --locked --features cli
cargo about generate --config packaging/third-party-notices/about.toml --workspace \
  packaging/third-party-notices/about.hbs -o THIRD-PARTY-NOTICES.html
```

## LGPL libmpv per OS

| OS | Source | Check |
|---|---|---|
| Windows | `tools/fetch-libmpv.ps1`: zhongfly/mpv-winbuild `mpv-dev-lgpl-x86_64` archive, pinned by URL and SHA-256 | `-Dgpl=false` appears in the DLL's embedded mpv configuration (checked: present; `-Dgpl=true` absent) |
| macOS, Linux | `tools/make-lgpl-libmpv.sh PREFIX`: FFmpeg 7.1.1 (no `--enable-gpl`/`--enable-nonfree`, `--enable-version3`), libplacebo v7.387.0, mpv 0.42.0 with `-Dgpl=false -Dlibmpv=true`; every download pinned by SHA-256 | The script refuses an FFmpeg `config.h` with `CONFIG_GPL` or `CONFIG_NONFREE` set and checks `-Dgpl=false` in the library |

The libmpv `SOURCE.txt` in each package (`packaging/windows/LIBMPV-SOURCE.txt`,
`packaging/LIBMPV-SOURCE-unix.txt`) names the exact sources and how to replace the library. Keep it in
step when a pin changes. Releases only point to the upstream libmpv and FFmpeg sources this way; they do
not mirror them.

## Windows

Needs Rust (MSVC toolchain), 7-Zip, cargo-about and, for the `.msi`, the WiX Toolset 5 .NET tool:

```powershell
pwsh tools/fetch-libmpv.ps1
cargo install cargo-about --locked --features cli
dotnet tool install --global wix --version 5.0.2
pwsh packaging/windows/make-windows-packages.ps1            # -OutDir dist -SkipMsi -SkipCompile
```

Output in `dist/`: the `.zip`, the `.msi` and the unpacked staging folder. The `.msi`
(`packaging/windows/interdvd.wxs`) installs per user into `%LOCALAPPDATA%\Programs\InterDVD` without
administrator rights, adds Start menu entries for the player and the packer, and uninstalls from
Settings > Apps. Checking a new `.msi` without installing it: `msiexec /a <file>.msi /qn TARGETDIR=<empty dir>`
extracts the files it would install.

Release binaries are window applications (no console window). The player shows start-up errors in a
message box and still writes its log to stderr when that is redirected.

## macOS (universal .dmg)

libmpv and its libraries are compiled natively on each architecture, then joined:

```sh
brew install meson ninja nasm pkg-config libass && python3 -m pip install jinja2
tools/make-lgpl-libmpv.sh "$HOME/libmpv"                          # on each Mac
packaging/macos/make-macos-dmg.sh slice "$HOME/libmpv" dist/slice-$(uname -m)
# copy both slices to one Mac, then:
packaging/macos/make-macos-dmg.sh merge dist/slice-arm64 dist/slice-x86_64 dist
```

`slice` collects libmpv and every non-system library it needs (rewritten to `@rpath`); `merge` joins
each binary and library with `lipo`, lays out `InterDVD Player.app` (libmpv in `Contents/Frameworks`),
`InterDVD Packer.app` and `Command line/dvd-packer-cli`, signs ad hoc and writes the `.dmg` with
`hdiutil`. The apps are not notarised: Gatekeeper asks on first start (right-click > Open). Developer ID
signing and notarisation are open (see the plan backlog). If the universal build costs too much, ship the
arm64 slice alone first and say so in the release notes.

## Linux (.AppImage)

```sh
sudo apt-get install meson ninja-build nasm pkg-config python3-jinja2 libass-dev libpulse-dev \
  libasound2-dev libgl-dev libx11-dev libxrandr-dev libxkbcommon-dev libwayland-dev libgtk-3-dev zlib1g-dev
tools/make-lgpl-libmpv.sh "$HOME/libmpv"
packaging/linux/make-linux-appimage.sh "$HOME/libmpv" dist
```

linuxdeploy (pinned release, SHA-256 checked) collects the libraries a desktop may lack. Build on the
oldest distribution to support (the workflow uses Ubuntu 22.04). Without FUSE set
`APPIMAGE_EXTRACT_AND_RUN=1`.

## Release workflow

`.github/workflows/release.yml` runs on a `v*` tag or by hand: licence gate, then the Windows job
(`fetch-libmpv.ps1`, `make-windows-packages.ps1`), the macOS slice jobs (arm64 on `macos-15`, x86_64 on
`macos-15-intel`) and merge job, and the Linux job; on a tag it drafts a GitHub release with all files,
the notes marking macOS and Linux unverified. A person publishes the draft after trying the packages.
The workflow was checked with actionlint and shellcheck; it has not run yet.

## Before publishing

1. `cargo deny check licenses`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.
2. Trace parity (`tools/trace-diff.py`, dev only) and the player's live traces equal the CLI traces.
3. Unpack the `.zip` (or extract the `.msi`) into an empty folder and: play a packed file with menus, play a
   plain file, open a disc in the packer window, `dvd-packer-cli inspect` a disc.
4. On a clean machine or VM (no Rust, no ffmpeg): the packer explains how to get ffmpeg; the player starts
   from the package alone.
