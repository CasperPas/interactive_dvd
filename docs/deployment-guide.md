# Deployment Guide: InterDVD packages

How the download-and-run packages are made. InterDVD has no server side, no auto-update and no
network access; deployment means producing the packages and publishing them as release files.

| OS | Package | Status |
|---|---|---|
| Windows x86_64 | `InterDVD-<version>-windows-x86_64.zip` (portable), `.msi` (per-user install) | Made and run on Windows 11 |
| macOS arm64 (Apple Silicon) | `InterDVD-<version>-macos-arm64.dmg` | Built and run on an Apple M5 Pro, macOS 27.0.1. Intel and universal builds are scripted, not run |
| Linux x86_64 | `InterDVD-<version>-linux-x86_64.AppImage` | Built on Ubuntu 22.04 and run in containers (Debian 13 X11 and Wayland, Ubuntu 22.04 and 24.04, software rendering); not run on a physical Linux desktop. Published labelled unverified |

Every package contains `dvd-player`, `dvd-packer-gui`, `dvd-packer-cli`, an LGPL libmpv as a separate
shared library, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES.html` and a libmpv licence folder (`LGPL-2.1.txt`,
`LGPL-3.0.txt`, `GPL-3.0.txt`, `SOURCE.txt`). The macOS apps also carry this `Licences` folder inside
`Contents/Resources`. No package contains ffmpeg; the scripts stop if one does.

## Licence gate

`cargo deny check licenses` must pass before any package is made (allow list in `deny.toml`: permissive
licences only; any GPL/LGPL/AGPL crate fails). The release workflow runs it as the first job.

## Icons

`packaging/icons/` holds three files per app, `dvd-player` and `dvd-packer`:

- `.ico` (16 to 256 pixels): embedded in the Windows programs by each crate's `build.rs`, and used by the
  `.msi` for its shortcuts and its entry in Settings > Apps;
- `.png` (512 pixels): the window icon on Windows and Linux, and the AppImage's icon;
- `-macos.png` (1024 pixels, Apple's margins): made into each app's `.icns`.

The AppImage has one desktop entry, `dvd-player.desktop`, for the player.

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

## macOS (.dmg)

Build on the Mac itself (Xcode command line tools, Rust, Homebrew):

```sh
brew install meson ninja nasm pkg-config libass dav1d ffmpeg bash && python3 -m pip install jinja2
tools/make-lgpl-libmpv.sh "$HOME/libmpv"                          # LGPL libmpv, -Dgpl=false
packaging/macos/make-macos-dmg.sh slice "$HOME/libmpv" dist/slice-$(uname -m)
packaging/macos/make-macos-dmg.sh single dist/slice-arm64 dist    # Apple Silicon .dmg
```

`brew install ffmpeg` is for running the packer, not for the package (no ffmpeg is bundled). `dav1d`
is needed by the libmpv build (its AV1 decoder). Run the scripts with Homebrew's `bash`
(`bash packaging/macos/make-macos-dmg.sh ...`). `slice` collects libmpv and every non-system library it needs (rewritten to
`@rpath`) and copies the licence texts into `licences/`; `single` lays out one slice as `InterDVD Player.app` (libmpv in `Contents/Frameworks`),
`InterDVD Packer.app` and `Command line/dvd-packer-cli`, signs ad hoc and writes the `.dmg` with
`hdiutil`. The Intel slice (`slice` on an Intel Mac) and the `merge` command that joins both slices
into a universal `.dmg` are scripted but have not run. The apps are not notarised: macOS blocks the first
start; users open them through System Settings > Privacy & Security > Open Anyway. Developer ID signing
and notarisation are open (see the plan backlog).

## Linux (.AppImage)

```sh
sudo apt-get install ninja-build nasm pkg-config python3-jinja2 libass-dev libdav1d-dev libpulse-dev \
  libasound2-dev libgl-dev libx11-dev libxrandr-dev libxkbcommon-dev libwayland-dev libgtk-3-dev zlib1g-dev
python3 -m pip install --user meson==1.7.2    # Ubuntu 22.04's meson (0.61) is too old for mpv
tools/make-lgpl-libmpv.sh "$HOME/libmpv"
APPIMAGE_EXTRACT_AND_RUN=1 packaging/linux/make-linux-appimage.sh "$HOME/libmpv" dist
```

linuxdeploy (pinned release, SHA-256 checked) collects the libraries a desktop may lack. Build on the
oldest distribution to support (the workflow uses Ubuntu 22.04). Without FUSE set
`APPIMAGE_EXTRACT_AND_RUN=1`. The script fails if a bundled distribution library has no copyright
file; those files, and the licence texts they cite, are in `usr/share/doc/interdvd/bundled-libraries`
inside the AppImage.

Status: the x86_64 AppImage was built in an Ubuntu 22.04 container and run in containers (Debian 13
X11 and Wayland with sway, Ubuntu 22.04 and 24.04, software rendering). Not yet run on a physical
Linux desktop; FUSE mounting and hardware decoding are untested.

## Release workflow

`.github/workflows/release.yml` runs on a `v*` tag or by hand: licence gate, then the Windows job
(`fetch-libmpv.ps1`, `make-windows-packages.ps1`), the macOS slice jobs (arm64 on `macos-15`, x86_64 on
`macos-15-intel`) and merge job, and the Linux job; on a tag it drafts a GitHub release with all files,
the notes marking macOS and Linux unverified. A person publishes the draft after trying the packages.
The workflow was checked with actionlint and shellcheck; it has not run yet on GitHub.

## Before publishing

1. `cargo deny check licenses`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.
2. Trace parity (`tools/trace-diff.py`, dev only) and the player's live traces equal the CLI traces.
3. Unpack the `.zip` (or extract the `.msi`) into an empty folder and: play a packed file with menus, play a
   plain file, open a disc in the packer window, `dvd-packer-cli inspect` a disc.
4. On a clean machine or VM (no Rust, no ffmpeg): the packer explains how to get ffmpeg; the player starts
   from the package alone.
