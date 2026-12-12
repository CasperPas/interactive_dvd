# Deployment Guide: InterDVD packages

How the download-and-run packages are made. InterDVD has no server side, no auto-update and no
network access; deployment means producing the packages and publishing them as release files.

| OS | Package | Status |
|---|---|---|
| Windows x86_64 | `InterDVD-<version>-windows-x86_64.zip` (portable), `.msi` (per-user install) | Version 0.2.0 with FFmpeg 9.1: the `.zip` and the extracted `.msi` packed a disc with SVT-AV1 and HEVC NVENC on Windows 11 with `PATH` reduced to `System32`. Installing the `.msi` over 0.1.0, and a clean Windows machine, are not tested |
| macOS arm64 (Apple Silicon) | `InterDVD-<version>-macos-arm64.dmg` | Built and run on an Apple M5 Pro, macOS 27.0.1, with the bundled FFmpeg. The universal `.dmg` is merged by the release workflow; its Intel half was started under Rosetta only, not on an Intel Mac |
| Linux x86_64 | `InterDVD-<version>-linux-x86_64.AppImage` | Built on Ubuntu 22.04 with the bundled FFmpeg 9.1 (glibc 2.35 baseline). Run in fresh Ubuntu 22.04, Ubuntu 24.04 and Debian 13 containers (Xvfb, software rendering, no ffmpeg or libva): the packer lists svt-av1, packs a test disc with SVT-AV1 and the bundled ffprobe reads the result; the player plays the packed file's menu. Not run on a physical Linux desktop; FUSE mounting and GPU encoders are not tested. Published labelled unverified |

Every package contains `dvd-player`, `dvd-packer-gui`, `dvd-packer-cli`, an LGPL libmpv as a separate
shared library, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES.html` and a libmpv licence folder (`LGPL-2.1.txt`,
`LGPL-3.0.txt`, `GPL-3.0.txt`, `SOURCE.txt`). The macOS apps also carry this `Licences` folder inside
`Contents/Resources`.

Every package also contains FFmpeg 9.1 (LGPL 2.1 or later) as a replaceable program beside the packer:
`ffmpeg/` on Windows, `Contents/Helpers/ffmpeg` and `Command line/ffmpeg` on macOS, and
`usr/lib/interdvd/ffmpeg` in the AppImage. Its notices are in `licenses/ffmpeg/` (macOS: `Licences/ffmpeg/`;
AppImage: `usr/share/doc/interdvd/ffmpeg/`): the LGPL 2.1 text, the licence of each codec library, and
`SOURCE.txt` (sources with versions and SHA-256, the configuration of the programs from `ffmpeg -buildconf`,
and how to replace them). The corresponding source, `ffmpeg-sources-<version>.tar.xz`, is published beside
the packages. The scripts stop if an FFmpeg program sits anywhere else in a package.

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
not mirror them. The FFmpeg program bundle is the exception: its source archive is published with the packages.

## FFmpeg program bundle per OS

`tools/ffmpeg-pins.sh` pins FFmpeg 9.1 and every codec library by version and SHA-256.
`tools/make-lgpl-ffmpeg.sh TARGET PREFIX` builds it without `--enable-gpl`, `--enable-nonfree` or
`--enable-version3`; `TARGET` is `win64` or `native`. `tools/make-lgpl-ffmpeg.sh source-archive OUT.tar.xz`
writes the source archive (every pinned archive except AMF, whose MIT headers are kept as `amf-include/`;
`SHA256SUMS` lists every file). The archive is rebuilt from the pins by the release workflow.

| OS | Build | Check |
|---|---|---|
| Windows | `tools/make-lgpl-ffmpeg.sh win64 PREFIX` on a Linux host with Docker (the release workflow's `ffmpeg-win64` job, in a pinned Debian builder image). Then `pwsh tools/fetch-ffmpeg.ps1 -From PREFIX` copies the bundle to `third_party/ffmpeg/`, checking each listed file against `tools/ffmpeg-windows-bundle.sha256` | `make-windows-packages.ps1` runs `tools/check-lgpl-ffmpeg.sh --platform win64 third_party/ffmpeg/bin` first: `-buildconf`, `-L`, the parts the packer needs, a test encode per encoder. The DLL import check needs `objdump`; where it is absent (Windows hosts) the check prints a skip line and does not fail |
| macOS | `tools/make-lgpl-ffmpeg.sh native PREFIX` on the Mac (Homebrew: cmake, ninja, nasm, pkg-config, gnupg, meson, libass, dav1d) | The script checks the bundle (`--platform macos`) after the build |
| Linux | `tools/make-lgpl-ffmpeg.sh native PREFIX` on a Linux host with Docker (in the AppImage job) | The script checks the bundle (`--platform linux`); the AppImage script checks that the programs load only the bundle and the system |

Checking a bundle by hand: `bash tools/check-lgpl-ffmpeg.sh --platform <win64|linux|macos> <PREFIX>/bin`
(`bash`, Git Bash on Windows); the last line is `PASS` or `FAILED`.

## Windows

Needs Rust (MSVC toolchain), Git for Windows (its bash runs the FFmpeg check), cargo-about and, for the
`.msi`, the WiX Toolset 5 .NET tool. The FFmpeg bundle comes from a folder built by the win64 build above:

```powershell
pwsh tools/fetch-libmpv.ps1
pwsh tools/fetch-ffmpeg.ps1 -From <folder of the win64 bundle>
cargo install cargo-about --locked --features cli
dotnet tool install --global wix --version 5.0.2
pwsh packaging/windows/make-windows-packages.ps1            # -OutDir dist -SkipMsi -SkipCompile
```

Output in `dist/`: the `.zip`, the `.msi` and the unpacked staging folder. `-OutDir` is taken relative to the
repository root (for example `../out`). Check the FFmpeg in a package with `ffmpeg\ffmpeg.exe -hide_banner -buildconf`:
the output must not name `--enable-gpl`, `--enable-nonfree` or `--enable-version3`. The `.msi`
(`packaging/windows/interdvd.wxs`) installs per user into `%LOCALAPPDATA%\Programs\InterDVD` without
administrator rights, adds Start menu entries for the player and the packer, and uninstalls from
Settings > Apps. Checking a new `.msi` without installing it: `msiexec /a <file>.msi /qn TARGETDIR=<empty dir>`
extracts the files it would install.

Release binaries are window applications (no console window). The player shows start-up errors in a
message box and still writes its log to stderr when that is redirected.

## macOS (.dmg)

Build on the Mac itself (Xcode command line tools, Rust, Homebrew):

```sh
brew install cmake ninja nasm pkg-config gnupg meson libass dav1d bash && python3 -m pip install jinja2
tools/make-lgpl-libmpv.sh "$HOME/libmpv"                          # LGPL libmpv, -Dgpl=false
tools/make-lgpl-ffmpeg.sh native "$HOME/idvd-ffmpeg"              # FFmpeg 9.1 program bundle
packaging/macos/make-macos-dmg.sh slice "$HOME/libmpv" "$HOME/idvd-ffmpeg" dist/slice-$(uname -m)
packaging/macos/make-macos-dmg.sh single dist/slice-arm64 dist    # Apple Silicon .dmg
```

Run the scripts with Homebrew's `bash` (`bash packaging/macos/make-macos-dmg.sh ...`). `dav1d` is
needed by the libmpv build (its AV1 decoder); the FFmpeg bundle builds its own. `brew install ffmpeg` is
not needed for the package. Before testing a package, unlink Homebrew's ffmpeg (`brew unlink ffmpeg`, then
`brew link ffmpeg` afterwards) so that the bundled copy is the one found.
`slice` collects libmpv and every non-system library it needs (rewritten to `@rpath`), copies the licence
texts into `licences/`, and copies the FFmpeg programs and libraries into `ffmpeg/`. `single` lays out one
slice as `InterDVD Player.app` (libmpv in `Contents/Frameworks`), `InterDVD Packer.app` (FFmpeg in
`Contents/Helpers/ffmpeg`) and `Command line/dvd-packer-cli` (FFmpeg in `Command line/ffmpeg`), signs ad
hoc inside out and writes the `.dmg` with `hdiutil`. The release workflow makes the Intel slice
(`slice` on an Intel Mac) and joins both with `merge` into a universal `.dmg`; a library that only one slice
has (Homebrew versions differ on Intel) is copied as it is. A package needs the macOS release its Homebrew
libraries were built for: 15 from the workflow. The apps are
not notarised: macOS blocks the first start; users open them through System Settings > Privacy & Security >
Open Anyway. Developer ID signing and notarisation are open (see the plan backlog).

## Linux (.AppImage)

```sh
sudo apt-get install ninja-build nasm pkg-config python3-jinja2 libass-dev libdav1d-dev libpulse-dev \
  libasound2-dev libgl-dev libx11-dev libxrandr-dev libxkbcommon-dev libwayland-dev libgtk-3-dev zlib1g-dev
python3 -m pip install --user meson==1.7.2    # Ubuntu 22.04's meson (0.61) is too old for mpv
tools/make-lgpl-libmpv.sh "$HOME/libmpv"
tools/make-lgpl-ffmpeg.sh native "$HOME/idvd-ffmpeg"      # needs Docker
APPIMAGE_EXTRACT_AND_RUN=1 packaging/linux/make-linux-appimage.sh "$HOME/libmpv" "$HOME/idvd-ffmpeg" dist
```

linuxdeploy (pinned release, SHA-256 checked) collects the libraries a desktop may lack. Build on the
oldest distribution to support (the workflow uses Ubuntu 22.04). Without FUSE set
`APPIMAGE_EXTRACT_AND_RUN=1`. The script fails if a bundled distribution library has no copyright
file; those files, and the licence texts they cite, are in `usr/share/doc/interdvd/bundled-libraries`
inside the AppImage. The FFmpeg bundle is copied to `usr/lib/interdvd/ffmpeg` (its own folder, so it is
not mixed with libmpv's FFmpeg in `usr/lib`); the symbolic links of its libraries are kept.

Status: the AppImage with the FFmpeg 9.1 bundle was built in an Ubuntu 22.04 container (the FFmpeg bundle
from `tools/ffmpeg-linux.Dockerfile`; `tools/check-linux-glibc-baseline.sh` finds no symbol newer than glibc 2.35,
libstdc++ 3.4.30 or CXXABI 1.3.13 in it or the AppImage). It was run in
fresh Ubuntu 22.04, Ubuntu 24.04 and Debian 13 containers under Xvfb with software rendering, with no ffmpeg and no
libva installed. Those containers received the desktop libraries that linuxdeploy leaves out of the AppImage (its
exclude list: GL, X11 and XCB, Wayland client, ALSA, PulseAudio, HarfBuzz, FriBidi, libgpg-error, fonts); a desktop
must provide them as well. Not run on a physical Linux desktop; FUSE mounting (`APPIMAGE_EXTRACT_AND_RUN=1` was
used) and GPU encoders are untested. The included FFmpeg has no VAAPI encoder: VAAPI is off in it and in libmpv on Linux.

## Release workflow

`.github/workflows/release.yml` runs on a `v*` tag or by hand. The jobs: licence gate; `ffmpeg-win64`
(builds the Windows FFmpeg bundle in the builder image, cached on the pins' hash) and `source` (the source
archive); the Windows job (`fetch-libmpv.ps1`, `fetch-ffmpeg.ps1`, `make-windows-packages.ps1`); the macOS
slice jobs (arm64 on `macos-15`, x86_64 on `macos-15-intel`, each building FFmpeg natively) and the job
that writes the arm64 and universal `.dmg`; and the Linux job (builds FFmpeg, then the AppImage). On a tag it publishes a GitHub release with all
files; its notes say what is unverified. Publishing a release also redeploys the landing page (below), so its download links follow without a site change.
To try the builds without a release, run it by hand on a branch (`gh workflow run release.yml --ref BRANCH`).

## Landing page (GitHub Pages)

The page in `site/` is published by `.github/workflows/pages.yml`, separately from the packages. It runs on a
push to `main` that changes `site/**` or the workflow, when a release is published, and by hand (`gh workflow run pages.yml`). Pages uses
the workflow as its source (`gh api -X POST repos/CasperPas/interactive_dvd/pages -f build_type=workflow`);
the address is `https://casperpas.github.io/interactive_dvd/`. To roll back, revert the commit on `main`, or turn Pages off
with `gh api -X DELETE repos/CasperPas/interactive_dvd/pages`.

The page's download links carry no hardcoded version: `site/index.html` holds placeholders
(`%%TAG%%`, `%%URL_...%%`, `%%NAME_...%%`, `%%SIZE_...%%`) that `tools/generate-site-downloads.py`
fills from the latest release at deploy time, and the page's script asks the GitHub API for the
latest release again and swaps in that release's files. A new release therefore needs no site
change: bump the version in `Cargo.toml`, tag, and both the release and the redeployed page follow.

The pictures in `site/images/` come from the demo disc made by `tools/demo-disc/make-demo-disc.py`
(Big Buck Bunny, CC BY 3.0). To retake them: pack the disc, run the packer and player scripts in
`tools/demo-disc/` against the installed apps, convert the captures with `cwebp`, and check that no
picture shows a personal path or name. The steps are in the header of `make-demo-disc.py`. Commit the new
`.webp` files with the change.

## Before publishing

1. `cargo deny check licenses`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.
2. Trace parity (`tools/trace-diff.py`, dev only) and the player's live traces equal the CLI traces.
3. Unpack the `.zip` (or extract the `.msi`) into an empty folder and: play a packed file with menus, play a
   plain file, open a disc in the packer window, `dvd-packer-cli inspect` a disc, and pack a disc with the
   packer's bundled ffmpeg while `PATH` holds no ffmpeg.
4. On a clean machine or VM (no Rust, no ffmpeg): the packer uses the bundled ffmpeg; the player starts
   from the package alone.
