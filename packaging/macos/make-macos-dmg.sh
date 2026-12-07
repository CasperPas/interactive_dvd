#!/usr/bin/env bash
# Makes the macOS universal .dmg of InterDVD in two stages, because the LGPL libmpv
# and its dependencies are compiled natively on each architecture:
#
#   make-macos-dmg.sh slice LIBMPV_PREFIX OUT_DIR
#       On one Mac (Apple Silicon or Intel): compile the three programs for this
#       machine's architecture and collect libmpv (from tools/make-lgpl-libmpv.sh)
#       with every non-system library it needs into OUT_DIR/{bin,lib}, install
#       names rewritten to @rpath.
#
#   make-macos-dmg.sh merge SLICE_ARM64 SLICE_X86_64 OUT_DIR
#       Join both slices with lipo into universal binaries and libraries, lay out
#       "InterDVD Player.app" (libmpv in Contents/Frameworks), "InterDVD Packer.app"
#       and the command-line packer with the notices, sign ad hoc and write
#       OUT_DIR/InterDVD-<version>-macos-universal.dmg.
#
# Status: written and statically checked (shellcheck) on Windows; not yet run on a
# Mac. Builds are signed ad hoc only and not notarised (see docs/user-guide.md).
# ffmpeg (the program) is never bundled; libmpv's FFmpeg libraries are.

set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)
BINS=(dvd-player dvd-packer-gui dvd-packer-cli)

die() { echo "error: $*" >&2; exit 1; }

# Non-system libraries a Mach-O file links to (absolute paths).
deps_of() {
    otool -L "$1" | tail -n +2 | awk '{print $1}' |
        grep -v -e '^/usr/lib/' -e '^/System/' -e '^@' || true
}

# Copies libmpv and, recursively, every non-system library it needs into $2,
# then points all their references at @rpath (resolved via @loader_path).
collect_libs() {
    local libmpv=$1 dest=$2 queue=("$1") seen=" " lib dep name
    mkdir -p "$dest"
    while [ ${#queue[@]} -gt 0 ]; do
        lib=${queue[0]}
        queue=("${queue[@]:1}")
        lib=$(cd "$(dirname "$lib")" && pwd -P)/$(basename "$lib")
        name=$(basename "$lib")
        case "$seen" in *" $name "*) continue ;; esac
        seen="$seen$name "
        cp -L "$lib" "$dest/$name"
        chmod u+w "$dest/$name"
        while IFS= read -r dep; do
            [ -n "$dep" ] && queue+=("$dep")
        done < <(deps_of "$lib")
    done
    for f in "$dest"/*.dylib; do
        install_name_tool -id "@rpath/$(basename "$f")" "$f"
        while IFS= read -r dep; do
            [ -n "$dep" ] || continue
            install_name_tool -change "$dep" "@rpath/$(basename "$dep")" "$f"
        done < <(deps_of "$f")
        install_name_tool -add_rpath @loader_path "$f" 2>/dev/null || true
    done
    [ -f "$dest/$(basename "$libmpv")" ] || die "libmpv missing after collection"
}

slice() {
    local prefix=${1:?LIBMPV_PREFIX} out=${2:?OUT_DIR} arch target
    arch=$(uname -m)
    case "$arch" in
        arm64) target=aarch64-apple-darwin ;;
        x86_64) target=x86_64-apple-darwin ;;
        *) die "unknown architecture $arch" ;;
    esac
    rm -rf "$out" && mkdir -p "$out/bin"
    (cd "$ROOT" && cargo build --release --locked --target "$target" \
        -p dvd-player -p dvd-packer-gui -p dvd-packer-cli)
    for b in "${BINS[@]}"; do cp "$ROOT/target/$target/release/$b" "$out/bin/"; done
    collect_libs "$prefix/lib/libmpv.2.dylib" "$out/lib"
    echo "$arch" >"$out/ARCH"
    echo "slice $arch -> $out"
}

# Writes an app bundle's Info.plist.
info_plist() { # name exe id
    cat <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$1</string>
  <key>CFBundleDisplayName</key><string>$1</string>
  <key>CFBundleExecutable</key><string>$2</string>
  <key>CFBundleIdentifier</key><string>$3</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright 2026 Le Tuan Linh. Apache-2.0.</string>
EOF
    # Optional extra keys (the player's document types), inserted before </dict>.
    if [ -n "${4:-}" ]; then printf '%s\n' "$4"; fi
    cat <<'EOF'
</dict>
</plist>
EOF
}

# Document type of the player: it opens Matroska files from Finder as a viewer,
# as an alternate choice (the user's default app for .mkv is not changed).
player_document_types() {
    cat <<'EOF'
  <key>UTImportedTypeDeclarations</key>
  <array>
    <dict>
      <key>UTTypeIdentifier</key><string>org.matroska.mkv</string>
      <key>UTTypeDescription</key><string>Matroska video</string>
      <key>UTTypeConformsTo</key><array><string>public.movie</string></array>
      <key>UTTypeTagSpecification</key>
      <dict>
        <key>public.filename-extension</key><array><string>mkv</string></array>
        <key>public.mime-type</key><array><string>video/x-matroska</string></array>
      </dict>
    </dict>
  </array>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Matroska video</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>org.matroska.mkv</string></array>
      <key>CFBundleTypeExtensions</key><array><string>mkv</string></array>
    </dict>
  </array>
EOF
}

merge() {
    local arm=${1:?SLICE_ARM64} x86=${2:?SLICE_X86_64} out=${3:?OUT_DIR}
    [ "$(cat "$arm/ARCH")" = arm64 ] || die "$arm is not the arm64 slice"
    [ "$(cat "$x86/ARCH")" = x86_64 ] || die "$x86 is not the x86_64 slice"
    local name="InterDVD-$VERSION-macos-universal"
    local stage="$out/$name" uni="$out/universal"
    rm -rf "$stage" "$uni" && mkdir -p "$stage" "$uni/bin" "$uni/lib"
    for kind in bin lib; do
        for f in "$arm/$kind"/*; do
            local n
            n=$(basename "$f")
            [ -f "$x86/$kind/$n" ] || die "$n exists only in the arm64 slice"
            lipo -create "$f" "$x86/$kind/$n" -output "$uni/$kind/$n"
        done
        for f in "$x86/$kind"/*; do
            [ -f "$arm/$kind/$(basename "$f")" ] || die "$(basename "$f") exists only in the x86_64 slice"
        done
    done

    local player="$stage/InterDVD Player.app/Contents" packer="$stage/InterDVD Packer.app/Contents"
    mkdir -p "$player/MacOS" "$player/Frameworks" "$packer/MacOS" "$stage/Command line" \
        "$stage/Licences/libmpv"
    cp "$uni/bin/dvd-player" "$player/MacOS/"
    cp "$uni/lib/"*.dylib "$player/Frameworks/"
    info_plist "InterDVD Player" dvd-player org.interdvd.player "$(player_document_types)" >"$player/Info.plist"
    cp "$uni/bin/dvd-packer-gui" "$packer/MacOS/"
    info_plist "InterDVD Packer" dvd-packer-gui org.interdvd.packer >"$packer/Info.plist"
    cp "$uni/bin/dvd-packer-cli" "$stage/Command line/"

    cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$stage/Licences/"
    cp "$ROOT/packaging/LIBMPV-SOURCE-unix.txt" "$stage/Licences/libmpv/SOURCE.txt"
    cp "$ROOT/packaging/licenses/"*.txt "$stage/Licences/libmpv/"
    (cd "$ROOT" && cargo about generate --config packaging/third-party-notices/about.toml \
        --workspace packaging/third-party-notices/about.hbs \
        -o "$stage/Licences/THIRD-PARTY-NOTICES.html")
    if [ -n "$(find "$stage" -iname 'ffmpeg*' -o -iname 'ffprobe*')" ]; then
        die "an ffmpeg program ended up in the package"
    fi

    # lipo and install_name_tool invalidate signatures; Apple Silicon needs one.
    codesign --force --deep -s - "$stage/InterDVD Player.app"
    codesign --force --deep -s - "$stage/InterDVD Packer.app"
    codesign --force -s - "$stage/Command line/dvd-packer-cli"
    ln -s /Applications "$stage/Applications"

    hdiutil create -volname "InterDVD $VERSION" -srcfolder "$stage" -ov -format UDZO \
        "$out/$name.dmg"
    echo "dmg: $out/$name.dmg"
}

case "${1:-}" in
    slice) shift; slice "$@" ;;
    merge) shift; merge "$@" ;;
    *) die "usage: make-macos-dmg.sh slice LIBMPV_PREFIX OUT_DIR | merge SLICE_ARM64 SLICE_X86_64 OUT_DIR" ;;
esac
