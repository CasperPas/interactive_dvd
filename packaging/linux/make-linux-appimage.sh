#!/usr/bin/env bash
# Makes the Linux x86_64 .AppImage of InterDVD: the three programs, the LGPL libmpv
# from tools/make-lgpl-libmpv.sh (with the FFmpeg and libplacebo libraries next to
# it) and the libraries they need that a desktop system may lack, collected by
# linuxdeploy. Running the AppImage starts the player; `InterDVD.AppImage packer`
# starts the packer window and `InterDVD.AppImage cli ...` the command-line packer.
#
# Status: written and statically checked (shellcheck) on Windows; not yet run on
# Linux. Published labelled unverified. ffmpeg (the program) is never bundled.
#
# Usage: packaging/linux/make-linux-appimage.sh LIBMPV_PREFIX OUT_DIR
# Needs: Rust, cargo-about, curl, and FUSE or APPIMAGE_EXTRACT_AND_RUN=1 for linuxdeploy.

set -euo pipefail

PREFIX=${1:?usage: make-linux-appimage.sh LIBMPV_PREFIX OUT_DIR}
OUT=${2:?usage: make-linux-appimage.sh LIBMPV_PREFIX OUT_DIR}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)
NAME="InterDVD-$VERSION-linux-x86_64"
LINUXDEPLOY_URL=https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
LINUXDEPLOY_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d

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

# Notices.
doc="$APPDIR/usr/share/doc/interdvd"
cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$doc/"
cp "$ROOT/packaging/LIBMPV-SOURCE-unix.txt" "$doc/libmpv/SOURCE.txt"
cp "$ROOT/packaging/licenses/"*.txt "$doc/libmpv/"
(cd "$ROOT" && cargo about generate --config packaging/third-party-notices/about.toml \
    --workspace packaging/third-party-notices/about.hbs -o "$doc/THIRD-PARTY-NOTICES.html")

# Entry point: player by default, `packer` / `cli` for the others.
cat >"$OUT/AppRun" <<'EOF'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
case "${1:-}" in
    packer) shift; exec "$HERE/usr/bin/dvd-packer-gui" "$@" ;;
    cli) shift; exec "$HERE/usr/bin/dvd-packer-cli" "$@" ;;
    *) exec "$HERE/usr/bin/dvd-player" "$@" ;;
esac
EOF
chmod 755 "$OUT/AppRun"

cat >"$OUT/interdvd.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=InterDVD Player
Comment=Play interactive DVD files and other media
Exec=dvd-player %f
Icon=interdvd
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

if [ -n "$(find "$APPDIR" -name 'ffmpeg' -o -name 'ffprobe')" ]; then
    echo "an ffmpeg program ended up in the AppDir" >&2
    exit 1
fi

(
    cd "$OUT"
    LDAI_OUTPUT="$NAME.AppImage" "$tool" --appdir "$APPDIR" \
        --executable "$APPDIR/usr/bin/dvd-player" \
        --executable "$APPDIR/usr/bin/dvd-packer-gui" \
        --executable "$APPDIR/usr/bin/dvd-packer-cli" \
        --library "$APPDIR/usr/lib/libmpv.so.2" \
        --desktop-file "$OUT/interdvd.desktop" \
        --icon-file "$ROOT/packaging/icons/interdvd.svg" \
        --custom-apprun "$OUT/AppRun" \
        --output appimage
)
echo "AppImage: $OUT/$NAME.AppImage"
