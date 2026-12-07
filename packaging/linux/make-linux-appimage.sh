#!/usr/bin/env bash
# Makes the Linux x86_64 .AppImage of InterDVD: the three programs, the LGPL libmpv
# from tools/make-lgpl-libmpv.sh (with the FFmpeg and libplacebo libraries next to
# it), the FFmpeg 9.1 program bundle from tools/make-lgpl-ffmpeg.sh native, and the
# libraries they need that a desktop system may lack, collected by linuxdeploy.
# Running the AppImage starts the player; `InterDVD.AppImage packer` starts the packer
# window and `InterDVD.AppImage cli ...` the command-line packer.
#
# The FFmpeg bundle is copied whole into usr/lib/interdvd/ffmpeg/ (bin/, lib/), apart
# from libmpv's own libraries in usr/lib. It is copied after linuxdeploy has run, so
# linuxdeploy never rewrites its programs or libraries; the finished AppImage is then
# extracted and checked against the bundle (same bytes, same links, the same libraries).
# The bundle's programs find their libraries through RUNPATH $ORIGIN/../lib.
#
# Status: the AppImage with the FFmpeg bundle was built in an Ubuntu 22.04 container and run in
# containers (Ubuntu 22.04, 24.04 and Debian 13 under Xvfb; software rendering, no ffmpeg or libva
# installed). It has not run on a physical Linux desktop, and its FUSE mount is not tested
# (APPIMAGE_EXTRACT_AND_RUN=1 is used).
#
# Usage: packaging/linux/make-linux-appimage.sh LIBMPV_PREFIX FFMPEG_PREFIX OUT_DIR
# Needs: Rust, cargo-about, curl, binutils, and FUSE or APPIMAGE_EXTRACT_AND_RUN=1 for linuxdeploy.
# Build it on Ubuntu 22.04: the AppImage must run on glibc 2.35 (checked by tools/check-linux-glibc-baseline.sh).

set -euo pipefail

PREFIX=${1:?usage: make-linux-appimage.sh LIBMPV_PREFIX FFMPEG_PREFIX OUT_DIR}
FFPREFIX=${2:?usage: make-linux-appimage.sh LIBMPV_PREFIX FFMPEG_PREFIX OUT_DIR}
OUT=${3:?usage: make-linux-appimage.sh LIBMPV_PREFIX FFMPEG_PREFIX OUT_DIR}
# FFmpeg licence texts copied into usr/share/doc/interdvd/ffmpeg/ (the same list as the macOS package).
FFMPEG_LICENCE_FILES="ffmpeg/COPYING.LGPLv2.1 ffmpeg/LICENSE.md svt-av1/LICENSE.md svt-av1/PATENTS.md
libvpx/LICENSE libvpx/PATENTS libopus/COPYING libvpl/LICENSE amf/LICENSE.txt nv-codec-headers/NOTICE.txt dav1d/COPYING"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)
NAME="InterDVD-$VERSION-linux-x86_64"
LINUXDEPLOY_URL=https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
LINUXDEPLOY_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d

# Manifest of a bundle folder (bin/ and lib/ under DIR): SHA-256 of each file, target of each link.
bundle_manifest() { # dir
    (cd "$1" && find bin lib -print | LC_ALL=C sort | while IFS= read -r p; do
        if [ -L "$p" ]; then echo "link $p -> $(readlink "$p")"
        elif [ -f "$p" ]; then echo "$(sha256sum "$p" | cut -d' ' -f1) $p"
        fi
    done)
}

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
APPDIR="$OUT/AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" "$APPDIR/usr/share/doc/interdvd/libmpv"

(cd "$ROOT" && cargo build --release --locked -p dvd-player -p dvd-packer-gui -p dvd-packer-cli)
for b in dvd-player dvd-packer-gui dvd-packer-cli; do
    install -m 755 "$ROOT/target/release/$b" "$APPDIR/usr/bin/"
done

# libmpv and the shared libraries make-lgpl-libmpv.sh installed with it.
cp -P "$PREFIX"/lib/libmpv.so* "$PREFIX"/lib/libav*.so* "$PREFIX"/lib/libsw*.so* \
    "$PREFIX"/lib/libplacebo.so* "$APPDIR/usr/lib/"
[ -e "$APPDIR/usr/lib/libmpv.so.2" ] || { echo "libmpv.so.2 missing" >&2; exit 1; }

# The FFmpeg bundle must be whole: its programs and the libraries they link.
[ -x "$FFPREFIX/bin/ffmpeg" ] && [ -x "$FFPREFIX/bin/ffprobe" ] || { echo "ffmpeg bundle missing in $FFPREFIX/bin" >&2; exit 1; }
compgen -G "$FFPREFIX/lib/libavcodec.so*" >/dev/null || { echo "no libavcodec in $FFPREFIX/lib" >&2; exit 1; }

# Notices.
doc="$APPDIR/usr/share/doc/interdvd"
cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$doc/"
cp "$ROOT/packaging/LIBMPV-SOURCE-unix.txt" "$doc/libmpv/SOURCE.txt"
cp "$ROOT/packaging/licenses/"*.txt "$doc/libmpv/"
# FFmpeg: licence texts, and the source notes with the configuration of the bundled programs.
ffdoc="$doc/ffmpeg"
for f in $FFMPEG_LICENCE_FILES; do
    mkdir -p "$ffdoc/$(dirname "$f")"
    cp "$FFPREFIX/licences/$f" "$ffdoc/$f"
done
{
    cat "$ROOT/packaging/FFMPEG-SOURCE.txt"
    echo
    "$FFPREFIX/bin/ffmpeg" -hide_banner -buildconf 2>&1
} >"$ffdoc/SOURCE.txt"
(cd "$ROOT" && cargo about generate --config packaging/third-party-notices/about.toml \
    --workspace packaging/third-party-notices/about.hbs -o "$doc/THIRD-PARTY-NOTICES.html")

# Entry point: player by default, `packer` / `cli` for the others.
# The programs find their libraries through RUNPATH ($ORIGIN/../lib, set by
# linuxdeploy), so AppRun does not export LD_LIBRARY_PATH: the packer's child
# ffmpeg would load the bundled libraries (undefined symbols on newer systems).
cat >"$OUT/AppRun" <<'EOF'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
case "${1:-}" in
    packer) shift; exec "$HERE/usr/bin/dvd-packer-gui" "$@" ;;
    cli) shift; exec "$HERE/usr/bin/dvd-packer-cli" "$@" ;;
    *) exec "$HERE/usr/bin/dvd-player" "$@" ;;
esac
EOF
chmod 755 "$OUT/AppRun"

# The entry is the player's: the AppImage's default program. Its file name and Icon
# match the window's app id ("dvd-player"), so desktops (Wayland especially) show the icon.
cat >"$OUT/dvd-player.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=InterDVD Player
Comment=Play interactive DVD files and other media
Exec=dvd-player %f
Icon=dvd-player
Categories=AudioVideo;Video;Player;
MimeType=video/x-matroska;
X-AppImage-Version=$VERSION
EOF

tool="$OUT/linuxdeploy-x86_64.AppImage"
if [ ! -f "$tool" ]; then
    curl -fsSL --retry 3 -o "$tool" "$LINUXDEPLOY_URL"
fi
echo "$LINUXDEPLOY_SHA256  $tool" | sha256sum -c -
chmod 755 "$tool"

# FFmpeg programs may sit only in the bundle's bin folder (checked again once it is copied in).
stray=$(find "$APPDIR" -type f \( -name ffmpeg -o -name ffprobe \))
if [ -n "$stray" ]; then
    echo "an ffmpeg program in the AppDir before the bundle: $stray" >&2
    exit 1
fi

# linuxdeploy must resolve libmpv's FFmpeg and libplacebo dependencies
# (libavcodec.so.61 and the rest) from $PREFIX/lib, which is not on the default
# search path, so the prefix goes on its library path for its calls only.
# Pass 1 deploys the AppDir; pass 2 packs it once the licences and the bundle are in place.
linuxdeploy_args=(
    --appdir "$APPDIR"
    --executable "$APPDIR/usr/bin/dvd-player"
    --executable "$APPDIR/usr/bin/dvd-packer-gui"
    --executable "$APPDIR/usr/bin/dvd-packer-cli"
    --library "$APPDIR/usr/lib/libmpv.so.2"
    --desktop-file "$OUT/dvd-player.desktop"
    --icon-file "$ROOT/packaging/icons/dvd-player.png"
    --custom-apprun "$OUT/AppRun"
)
(
    cd "$OUT"
    LD_LIBRARY_PATH="$PREFIX/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$tool" "${linuxdeploy_args[@]}"
)

# Licences of the distribution libraries that were bundled. Their licence
# texts require their copyright notices, and the Debian copyright files refer
# to /usr/share/common-licenses for the licence texts themselves. A library
# without a copyright file fails the build. The libraries built with libmpv
# (libmpv, FFmpeg, libplacebo) are covered by the libmpv folder.
bundled="$doc/bundled-libraries"
mkdir -p "$bundled/common-licenses"
while IFS= read -r lib; do
    case "$(basename "$lib")" in
        libmpv.so* | libav*.so* | libsw*.so* | libplacebo.so*) continue ;;
    esac
    # The AppDir holds copies: the package owns the system file the dynamic
    # linker resolves the same soname to. dpkg records either the /lib path or
    # the /usr/lib path (usrmerge), so both forms are tried.
    name=$(basename "$lib")
    # The cache is read into a variable: awk exiting early would close a pipe on ldconfig.
    cache=$(ldconfig -p)
    system=$(awk -v n="$name" '$1 == n { print $NF; exit }' <<<"$cache")
    # Private libraries (for example PulseAudio's) are not in the linker cache.
    [ -n "$system" ] || system=$(find /usr/lib -name "$name" -print -quit 2>/dev/null)
    owner=""
    if [ -n "$system" ]; then
        for candidate in "$system" "$(readlink -f "$system")" "/usr$system"; do
            owner=$(dpkg -S "$candidate" 2>/dev/null | head -n 1 | cut -d: -f1) || true
            [ -z "$owner" ] || break
        done
    fi
    if [ -z "$owner" ]; then
        echo "no installed package owns $lib" >&2
        exit 1
    fi
    copyright="/usr/share/doc/$owner/copyright"
    if [ ! -f "$copyright" ]; then
        echo "no copyright file for $owner ($lib)" >&2
        exit 1
    fi
    cp "$copyright" "$bundled/$owner.copyright"
    # grep exits 1 when the file cites no common-licenses text: that is not an error.
    # A name ends with a letter, digit or '+', so a sentence's full stop is not part of it.
    { grep -oE '/usr/share/common-licenses/[A-Za-z0-9]([A-Za-z0-9.+-]*[A-Za-z0-9+])?' "$copyright" || true; } | sort -u |
        while IFS= read -r text; do cp -L "$text" "$bundled/common-licenses/"; done
done < <(find "$APPDIR/usr/lib" -type f \( -name '*.so' -o -name '*.so.*' \) | sort)

# linuxdeploy's copies of FFmpeg libraries in usr/lib must be libmpv's own: a second FFmpeg
# there would be the duplicate the bundle is kept apart from.
while IFS= read -r lib; do
    name=$(basename "$lib")
    [ -e "$PREFIX/lib/$name" ] || { echo "usr/lib has an FFmpeg library libmpv does not use: $name" >&2; exit 1; }
done < <(find "$APPDIR/usr/lib" \( -name 'libav*.so*' -o -name 'libsw*.so*' \) -print)

# The FFmpeg program bundle, copied after linuxdeploy so that nothing rewrites it.
FFAPP="$APPDIR/usr/lib/interdvd/ffmpeg"
mkdir -p "$FFAPP"
cp -a "$FFPREFIX/bin" "$FFPREFIX/lib" "$FFAPP/"
[ "$(bundle_manifest "$FFPREFIX")" = "$(bundle_manifest "$FFAPP")" ] || { echo "the FFmpeg bundle copy differs from $FFPREFIX" >&2; exit 1; }
# The bundled programs must load only the bundle and the C/C++ runtime, and no symbol newer than Ubuntu 22.04.
bash "$ROOT/tools/check-lgpl-ffmpeg.sh" --platform linux --libraries-only "$FFAPP/bin"
bash "$ROOT/tools/check-linux-glibc-baseline.sh" "$APPDIR"

(
    cd "$OUT"
    LD_LIBRARY_PATH="$PREFIX/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" LDAI_OUTPUT="$NAME.AppImage" \
        "$tool" --appdir "$APPDIR" --output appimage
)

# Checks of the finished AppImage, extracted (no FUSE needed): the bundle inside is the bundle
# that was copied in, its programs load what the bundle holds, and every ELF file is within the baseline.
verify="$OUT/verify-extract"
rm -rf "$verify"; mkdir -p "$verify"
(cd "$verify" && "$OUT/$NAME.AppImage" --appimage-extract >/dev/null)
extracted="$verify/squashfs-root"
[ "$(bundle_manifest "$FFPREFIX")" = "$(bundle_manifest "$extracted/usr/lib/interdvd/ffmpeg")" ] \
    || { echo "the FFmpeg bundle in the AppImage differs from $FFPREFIX" >&2; exit 1; }
bash "$ROOT/tools/check-lgpl-ffmpeg.sh" --platform linux --libraries-only "$extracted/usr/lib/interdvd/ffmpeg/bin"
bash "$ROOT/tools/check-linux-glibc-baseline.sh" "$extracted"
rm -rf "$verify"

echo "AppImage: $OUT/$NAME.AppImage"
