#!/usr/bin/env bash
# Makes the macOS .dmg of InterDVD. libmpv and its dependencies are compiled natively on
# each architecture (tools/make-lgpl-libmpv.sh plus Homebrew), and FFmpeg 9.1 is compiled
# natively too (tools/make-lgpl-ffmpeg.sh native), so the work is in stages:
#
#   make-macos-dmg.sh slice LIBMPV_PREFIX FFMPEG_PREFIX OUT_DIR
#       On one Mac (Apple Silicon or Intel): compile the three programs for this
#       machine's architecture, collect libmpv with every non-system library it needs
#       into OUT_DIR/{bin,lib}, install names rewritten to @rpath, and copy the FFmpeg
#       program bundle (ffmpeg, ffprobe, their libraries, licences) into OUT_DIR/ffmpeg.
#       Copies the licence texts of the libraries into OUT_DIR/licences/<owner>/ and writes
#       OUT_DIR/ARCH and OUT_DIR/LIBRARIES.tsv (library file, owner, version, source file).
#
#   make-macos-dmg.sh single SLICE OUT_DIR
#       Lays out one slice as the apps and the command-line packer and writes
#       OUT_DIR/InterDVD-<version>-macos-<arch>.dmg. Reads only SLICE and this repository.
#
#   make-macos-dmg.sh merge SLICE_ARM64 SLICE_X86_64 OUT_DIR
#       Joins both slices with lipo (a library only one slice has is copied as it is) and writes OUT_DIR/InterDVD-<version>-macos-universal.dmg.
#
# Every app has libmpv and its libraries in Contents/Frameworks, the licence texts of
# those libraries in Contents/Resources/Licences/bundled-libraries (owners and licences:
# bundled-libraries.tsv), its app icon (.icns from packaging/icons/dvd-player-macos.png or
# dvd-packer-macos.png, named by CFBundleIconFile), and
# LSMinimumSystemVersion set to the major version of the highest minos of its Mach-O
# files (see make_dmg). The packer app holds FFmpeg in Contents/Helpers/ffmpeg (the packer
# finds it there), and the command-line packer holds a second copy in Command line/ffmpeg.
# Licences/ffmpeg holds the FFmpeg licence texts and SOURCE.txt (sources, versions, the
# configuration of the programs). Each Mach-O file is signed, then each app, ad hoc.
#
# Status: the arm64 .dmg was built and run on Apple Silicon (macOS 27). The Intel slice comes
# from the release workflow and has not run on an Intel Mac. Builds are signed ad hoc only and not
# notarised (see docs/deployment-guide.md).

set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
VERSION=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)
BINS=(dvd-player dvd-packer-gui dvd-packer-cli)
LIBRARY_TABLE="$HERE/bundled-libraries.tsv"
PLAYER_ICON_KEY='  <key>CFBundleIconFile</key><string>dvd-player</string>'
PACKER_ICON_KEY='  <key>CFBundleIconFile</key><string>dvd-packer</string>'
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

die() { echo "error: $*" >&2; exit 1; }

# Resolves symlinks: prints the real absolute path of a file.
real_path() {
    local p=$1 link dir
    while [ -L "$p" ]; do
        link=$(readlink "$p")
        case "$link" in
            /*) p=$link ;;
            *) p=$(dirname "$p")/$link ;;
        esac
    done
    dir=$(cd "$(dirname "$p")" && pwd -P)
    echo "$dir/$(basename "$p")"
}

# Install names a Mach-O file links to, without its own id and without system libraries.
load_refs() {
    local id
    id=$(otool -D "$1" | sed -n 2p)
    otool -L "$1" | sed -n '2,$p' | awk '{print $1}' |
        grep -v -e '^/usr/lib/' -e '^/System/' | grep -v -x -F -e "$id" || true
}

# The LC_RPATH search paths of a Mach-O file, one per line.
rpaths_of() {
    otool -arch all -l "$1" | awk '/cmd LC_RPATH/ { want = 1; next } want && /path / { print $2; want = 0 }'
}

# Real path of the library that a reference names, as seen from the file making the reference.
resolve_ref() {
    local from=$1 ref=$2 dir rp rel cand=""
    dir=$(cd "$(dirname "$from")" && pwd -P)
    case "$ref" in
        /*) cand=$ref ;;
        @loader_path/*) cand=$dir/${ref#@loader_path/} ;;
        @rpath/*)
            rel=${ref#@rpath/}
            while IFS= read -r rp; do
                [ -n "$rp" ] || continue
                rp=${rp/#@loader_path/$dir}
                if [ -f "$rp/$rel" ]; then cand=$rp/$rel; break; fi
            done <<<"$(rpaths_of "$from")"
            ;;
        *) die "unexpected install name $ref in $from" ;;
    esac
    [ -n "$cand" ] && [ -f "$cand" ] || die "cannot find $ref (needed by $from)"
    real_path "$cand"
}

# Owner key (a row of bundled-libraries.tsv) of a library: its Homebrew formula, or the
# project it was built from source in the libmpv prefix.
owner_of() { # prefix real_path
    local prefix=$1 lib=$2 base rest
    case "$lib" in
        "$prefix"/lib/*)
            base=$(basename "$lib")
            case "$base" in
                libmpv.*) echo mpv ;;
                libplacebo.*) echo libplacebo ;;
                libav*.dylib | libsw*.dylib) echo ffmpeg ;;
                *) die "no owner for $lib in the libmpv prefix" ;;
            esac
            ;;
        */Cellar/*)
            rest=${lib#*/Cellar/}
            echo "${rest%%/*}"
            ;;
        *) die "$lib is neither in the libmpv prefix nor in Homebrew" ;;
    esac
}

# The Homebrew Cellar folder of a formula version that holds a library (".../Cellar/NAME/VERSION").
cellar_version_dir() {
    local rest formula
    case "$1" in
        */Cellar/*) ;;
        *) die "$1 is not in a Homebrew Cellar" ;;
    esac
    rest=${1#*/Cellar/}
    formula=${rest%%/*}
    rest=${rest#*/}
    echo "${1%%/Cellar/*}/Cellar/$formula/${rest%%/*}"
}

# Copies libmpv and, recursively, every non-system library it needs into DEST, one copy per
# real file. References become @rpath/<file name>, search paths are reduced to @loader_path,
# and each library is recorded in MANIFEST as: file name, owner, real source path.
collect_libs() { # prefix dest manifest libmpv_real_path
    local prefix=$1 dest=$2 manifest=$3 libmpv=$4
    local queue=("$libmpv") lib name ref target existing rps rp f owner
    : >"$manifest"
    mkdir -p "$dest"
    while [ "${#queue[@]}" -gt 0 ]; do
        lib=${queue[0]}
        queue=("${queue[@]:1}")
        name=$(basename "$lib")
        existing=$(awk -F'\t' -v n="$name" '$1 == n { print $3 }' "$manifest")
        if [ -n "$existing" ]; then
            [ "$existing" = "$lib" ] || die "two different files are named $name: $existing and $lib"
            continue
        fi
        cp "$lib" "$dest/$name"
        chmod u+w "$dest/$name"
        owner=$(owner_of "$prefix" "$lib")
        printf '%s\t%s\t%s\n' "$name" "$owner" "$lib" >>"$manifest"
        while IFS= read -r ref; do
            [ -n "$ref" ] || continue
            target=$(resolve_ref "$lib" "$ref")
            install_name_tool -change "$ref" "@rpath/$(basename "$target")" "$dest/$name"
            queue+=("$target")
        done <<<"$(load_refs "$lib")"
    done
    for f in "$dest"/*.dylib; do
        install_name_tool -id "@rpath/$(basename "$f")" "$f"
        rps=$(rpaths_of "$f")
        while IFS= read -r rp; do
            case "$rp" in
                "" | @*) ;;
                *) install_name_tool -delete_rpath "$rp" "$f" ;;
            esac
        done <<<"$rps"
        case $'\n'"$rps"$'\n' in
            *$'\n'@loader_path$'\n'*) ;;
            *) install_name_tool -add_rpath @loader_path "$f" ;;
        esac
    done
}

# Copies each owner's licence texts from the sources into SLICE/licences/<owner>/ and
# rewrites SLICE/LIBRARIES.tsv as: file name, owner, version, source file. The version is
# the one built or, for Homebrew libraries ("-" in bundled-libraries.tsv), the Cellar version
# in use. Single and merge read these copies, so they never need Homebrew or the source paths.
collect_licences() { # slice
    local manifest="$1/LIBRARIES.tsv" tmp="$1/LIBRARIES.tsv.tmp" licences="$1/licences"
    local name owner source row version spdx homepage files f src cellar
    rm -rf "$licences" && mkdir -p "$licences"
    : >"$tmp"
    while IFS=$'\t' read -r name owner source; do
        row=$(table_row "$owner")
        IFS=$'\t' read -r _ version spdx homepage files <<<"$row"
        case "$spdx" in
            GPL* | AGPL*) die "$owner is licensed $spdx only, which cannot be bundled" ;;
        esac
        if [ "$version" = - ]; then
            cellar=$(cellar_version_dir "$source")
            version=$(basename "$cellar")
        fi
        if [ ! -d "$licences/$owner" ]; then
            mkdir -p "$licences/$owner"
            for f in $files; do
                case "$f" in
                    cellar:*) src=$(cellar_version_dir "$source")/${f#cellar:} ;;
                    repo:*) src=$ROOT/packaging/licenses/${f#repo:} ;;
                    *) die "bad licence entry $f for $owner" ;;
                esac
                [ -f "$src" ] || die "licence text missing: $src"
                cp "$src" "$licences/$owner/"
            done
        fi
        printf '%s\t%s\t%s\t%s\n' "$name" "$owner" "$version" "$source" >>"$tmp"
    done <"$manifest"
    mv "$tmp" "$manifest"
}

# The FFmpeg program bundle (tools/make-lgpl-ffmpeg.sh native): the programs in bin/, the shared
# libraries in lib/, and the licence texts in licences/ beside SOURCE.txt, which holds the source
# notes and the configuration the programs were built with.
FFMPEG_LICENCE_FILES="ffmpeg/COPYING.LGPLv2.1 ffmpeg/LICENSE.md svt-av1/LICENSE.md svt-av1/PATENTS.md
libvpx/LICENSE libvpx/PATENTS libopus/COPYING libvpl/LICENSE amf/LICENSE.txt nv-codec-headers/NOTICE.txt dav1d/COPYING"

collect_ffmpeg() { # ffmpeg prefix, dest
    local src=$1 dest=$2 f
    rm -rf "$dest" && mkdir -p "$dest/bin" "$dest/lib" "$dest/licences"
    for f in ffmpeg ffprobe; do
        [ -f "$src/bin/$f" ] || die "$f is missing from $src/bin"
        cp -P "$src/bin/$f" "$dest/bin/"
    done
    # The programs load the libraries by major version (libavcodec.63.dylib). FFmpeg installs
    # those names as symbolic links to the full version; they are copied as plain files under
    # the name that is loaded, because the slices go through artifacts, which do not keep links.
    for f in avcodec avdevice avfilter avformat avutil swresample swscale; do
        set -- "$src/lib/lib$f".[0-9]*.dylib
        for f in "$@"; do
            case "$(basename "$f" .dylib)" in *.*.*) continue ;; esac
            cp -L "$f" "$dest/lib/"
        done
    done
    # A missing library shows here, not on the user's Mac.
    "$dest/bin/ffmpeg" -version >/dev/null && "$dest/bin/ffprobe" -version >/dev/null ||
        die "the copied ffmpeg does not start: a library is missing from $dest/lib"
    for f in $FFMPEG_LICENCE_FILES; do
        [ -f "$src/licences/$f" ] || die "licence text missing: $src/licences/$f"
        mkdir -p "$dest/licences/$(dirname "$f")"
        cp "$src/licences/$f" "$dest/licences/$f"
    done
    {
        cat "$ROOT/packaging/FFMPEG-SOURCE.txt"
        echo
        "$src/bin/ffmpeg" -hide_banner -buildconf 2>&1
    } >"$dest/licences/SOURCE.txt"
}

slice() {
    local prefix=${1:?LIBMPV_PREFIX} ffprefix=${2:?FFMPEG_PREFIX} out=${3:?OUT_DIR} arch target b
    prefix=$(cd "$prefix" && pwd -P)
    ffprefix=$(cd "$ffprefix" && pwd -P)
    arch=$(uname -m)
    case "$arch" in
        arm64) target=aarch64-apple-darwin ;;
        x86_64) target=x86_64-apple-darwin ;;
        *) die "unknown architecture $arch" ;;
    esac
    rm -rf "$out" && mkdir -p "$out/bin"
    out=$(cd "$out" && pwd -P)
    # The programs are copied from $ROOT/target, so cargo must not put them elsewhere.
    (cd "$ROOT" && CARGO_TARGET_DIR="$ROOT/target" cargo build --release --locked --target "$target" \
        -p dvd-player -p dvd-packer-gui -p dvd-packer-cli)
    for b in "${BINS[@]}"; do cp "$ROOT/target/$target/release/$b" "$out/bin/"; done
    collect_libs "$prefix" "$out/lib" "$out/LIBRARIES.tsv" "$(real_path "$prefix/lib/libmpv.2.dylib")"
    collect_licences "$out"
    collect_ffmpeg "$ffprefix" "$out/ffmpeg"
    echo "$arch" >"$out/ARCH"
    echo "slice $arch -> $out"
}

# Writes an app bundle's Info.plist. Args: name, executable, identifier, minimum macOS
# version, extra keys (may be empty).
info_plist() {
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
  <key>LSMinimumSystemVersion</key><string>$4</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright 2026 Le Tuan Linh. Apache-2.0.</string>
EOF
    if [ -n "${5:-}" ]; then printf '%s\n' "$5"; fi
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

# Highest minos (minimum macOS version) of the given Mach-O files.
highest_minos() {
    local f
    for f in "$@"; do vtool -show-build "$f" | awk '$1 == "minos" { print $2 }'; done |
        sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1
}

# Reads a version on stdin and prints its major version with ".0" (27.2 -> 27.0).
major_version() {
    awk -F. '{ print $1 ".0" }'
}

# The bundled-libraries.tsv row of an owner, with its fields after the owner.
table_row() {
    local row
    row=$(awk -F'\t' -v o="$1" '$1 == o' "$LIBRARY_TABLE" | head -n 1)
    [ -n "$row" ] || die "no licence row for $1 in bundled-libraries.tsv"
    echo "$row"
}

# Writes an .icns of an app icon: resized from its 1024-pixel PNG with sips, packed with
# iconutil. Args: source PNG, output file.
make_icns() {
    local src=$1 out=$2 iconset s
    iconset="$WORK/$(basename "$out" .icns).iconset"
    mkdir -p "$iconset"
    for s in 16 32 128 256 512; do
        sips -z "$s" "$s" "$src" --out "$iconset/icon_${s}x${s}.png" >/dev/null
        sips -z "$((s * 2))" "$((s * 2))" "$src" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
    done
    iconutil -c icns "$iconset" -o "$out"
}

# Copies each owner's licence texts from the slice's licences folder into OUT/<owner>/ and
# writes OUT/README.txt: one line per bundled file with its owner, version, licence, minimum
# macOS version and homepage.
bundle_licences() { # manifest out lib_dir licences_dir
    local manifest=$1 out=$2 lib=$3 licences=$4 name owner version spdx homepage minos row
    mkdir -p "$out"
    {
        echo "Libraries bundled in InterDVD Player.app/Contents/Frameworks, one line per file."
        echo "The licence texts of each owner are in the folder of that name."
        echo
        printf '%-28s %-12s %-14s %-36s %-8s %s\n' File Owner Version Licence minOS Homepage
    } >"$out/README.txt"
    while IFS=$'\t' read -r name owner version _; do
        row=$(table_row "$owner")
        IFS=$'\t' read -r _ _ spdx homepage _ <<<"$row"
        if [ ! -d "$out/$owner" ]; then
            [ -d "$licences/$owner" ] || die "no licence texts for $owner in the slice"
            cp -R "$licences/$owner" "$out/"
        fi
        minos=$(highest_minos "$lib/$name") || die "cannot read the minimum macOS version of $name"
        printf '%-28s %-12s %-14s %-36s %-8s %s\n' "$name" "$owner" "$version" "$spdx" \
            "$minos" "$homepage" >>"$out/README.txt"
    done <"$manifest"
    cat >>"$out/README.txt" <<'EOF'

Where a library is offered under several licences, the one listed is the one this package
relies on: FreeType under the FreeType Licence (FTL.TXT), graphite2 under the LGPL 2.1.
FFmpeg, mpv and libplacebo are compiled from the sources named in libmpv/SOURCE.txt. The other
libraries are the Homebrew formulas named by the Version column (Homebrew-core sources).

Portions of this software are copyright © 2026 The FreeType Project (https://freetype.org).
All rights reserved.
EOF
}

# Every Mach-O file of the package may load only system libraries and @rpath entries, and
# may search only @rpath, @loader_path and @executable_path. Fails when the package has no
# Mach-O files or a file cannot be read, so an empty check cannot pass.
check_package_links() { # stage
    local f ref rp refs rps files
    # Libraries and every executable file (the programs, the FFmpeg programs, the packer).
    files=$(find "$1" -type f \( -name '*.dylib' -o -perm -100 \) ! -path '*/Licences/*') ||
        die "cannot list the Mach-O files in $1"
    [ -n "$files" ] || die "no Mach-O files found in $1"
    while IFS= read -r f; do
        [ -n "$f" ] || continue
        refs=$(otool -arch all -L "$f") || die "otool cannot read $f"
        while IFS= read -r ref; do
            case "$ref" in
                /usr/lib/* | /System/* | @rpath/*) ;;
                *) die "$f loads $ref" ;;
            esac
        done <<<"$(awk '/^\t/ { print $1 }' <<<"$refs")" # the lines between are one heading per architecture
        rps=$(rpaths_of "$f") || die "otool cannot read the search paths of $f"
        while IFS= read -r rp; do
            case "$rp" in
                "" | @*) ;;
                *) die "$f searches $rp" ;;
            esac
        done <<<"$rps"
    done <<<"$files"
}

# Signs one FFmpeg program folder (bin/ and lib/, as collect_ffmpeg makes it): its libraries
# first, then the programs. Only regular files are signed, so symbolic links are left alone.
sign_ffmpeg() { # folder
    local f
    while IFS= read -r f; do codesign --force -s - "$f"; done < <(find "$1/lib" -type f -name '*.dylib')
    for f in ffmpeg ffprobe; do codesign --force -s - "$1/bin/$f"; done
}

# Checks the signatures of one FFmpeg program folder.
verify_ffmpeg() { # folder
    local f
    while IFS= read -r f; do codesign --verify --strict "$f"; done < <(find "$1/lib" -type f -name '*.dylib')
    for f in ffmpeg ffprobe; do codesign --verify --strict "$1/bin/$f"; done
}

# Lays out, signs and packs one set of binaries into OUT/NAME.dmg. Args: name, bin dir, lib dir, LIBRARIES.tsv,
# licence dir of the libraries, FFmpeg folder (bin/, lib/, licences/), out dir.
make_dmg() {
    local name=$1 bin=$2 lib=$3 manifest=$4 licences=$5 ffmpeg=$6 out=$7
    local stage="$WORK/$name" player packer lic f stray player_min packer_min
    player="$stage/InterDVD Player.app/Contents"
    packer="$stage/InterDVD Packer.app/Contents"
    lic="$stage/Licences"
    mkdir -p "$player/MacOS" "$player/Frameworks" "$player/Resources" \
        "$packer/MacOS" "$packer/Resources" "$packer/Helpers/ffmpeg" \
        "$stage/Command line/ffmpeg" "$lic/libmpv" "$lic/bundled-libraries" "$lic/ffmpeg" "$out"
    cp "$bin/dvd-player" "$player/MacOS/"
    cp "$lib/"*.dylib "$player/Frameworks/"
    cp "$bin/dvd-packer-gui" "$packer/MacOS/"
    cp "$bin/dvd-packer-cli" "$stage/Command line/"
    # The packer finds ffmpeg in Contents/Helpers/ffmpeg (beside its program) and beside the
    # command-line packer. Two copies: the packer app and the command line are each signed.
    cp -RP "$ffmpeg/bin" "$ffmpeg/lib" "$packer/Helpers/ffmpeg/"
    cp -RP "$ffmpeg/bin" "$ffmpeg/lib" "$stage/Command line/ffmpeg/"
    cp -R "$ffmpeg/licences/." "$lic/ffmpeg/"
    make_icns "$ROOT/packaging/icons/dvd-player-macos.png" "$player/Resources/dvd-player.icns"
    make_icns "$ROOT/packaging/icons/dvd-packer-macos.png" "$packer/Resources/dvd-packer.icns"

    # LaunchServices compares LSMinimumSystemVersion with the running Mac's version, so a
    # minor version from the build machine (27.2) would refuse to open on 27.0. Homebrew
    # builds per macOS major release and the libraries load on any later minor, so the
    # major version of the highest minos is used. The packer also counts its FFmpeg programs
    # and libraries, which run on the same Mac.
    player_min=$(highest_minos "$player/MacOS/dvd-player" "$player/Frameworks/"*.dylib | major_version)
    packer_min=$(highest_minos "$packer/MacOS/dvd-packer-gui" "$packer/Helpers/ffmpeg/bin/"* \
        "$packer/Helpers/ffmpeg/lib/"*.dylib | major_version)
    info_plist "InterDVD Player" dvd-player org.interdvd.player "$player_min" \
        "$PLAYER_ICON_KEY"$'\n'"$(player_document_types)" >"$player/Info.plist"
    info_plist "InterDVD Packer" dvd-packer-gui org.interdvd.packer "$packer_min" \
        "$PACKER_ICON_KEY" >"$packer/Info.plist"

    cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$lic/"
    cp "$ROOT/packaging/LIBMPV-SOURCE-unix.txt" "$lic/libmpv/SOURCE.txt"
    cp "$ROOT/packaging/licenses/GPL-3.0.txt" "$ROOT/packaging/licenses/LGPL-2.1.txt" \
        "$ROOT/packaging/licenses/LGPL-3.0.txt" "$lic/libmpv/"
    bundle_licences "$manifest" "$lic/bundled-libraries" "$lib" "$licences"
    (cd "$ROOT" && cargo about generate --config packaging/third-party-notices/about.toml \
        --workspace packaging/third-party-notices/about.hbs \
        -o "$lic/THIRD-PARTY-NOTICES.html")
    # FFmpeg programs may sit only in the two bundled folders.
    stray=$(find "$stage" -type f \( -iname 'ffmpeg*' -o -iname 'ffprobe*' \) \
        ! -path '*/Helpers/ffmpeg/bin/*' ! -path '*/Command line/ffmpeg/bin/*')
    [ -z "$stray" ] || die "an ffmpeg program outside the bundled folders: $stray"
    # The licences also go inside each app, so they stay with it when it is dragged out.
    cp -R "$lic" "$player/Resources/"
    cp -R "$lic" "$packer/Resources/"
    check_package_links "$stage"

    # install_name_tool and lipo invalidate signatures. Each dylib is signed first, then the
    # executable and the app that contains it; --deep is not used.
    for f in "$player/Frameworks/"*.dylib; do codesign --force -s - "$f"; done
    codesign --force -s - "$player/MacOS/dvd-player"
    codesign --force -s - "$stage/InterDVD Player.app"
    # The FFmpeg folders are nested code of the packer, so they are signed before the packer
    # program, the packer app that holds them and the command-line packer.
    sign_ffmpeg "$packer/Helpers/ffmpeg"
    sign_ffmpeg "$stage/Command line/ffmpeg"
    codesign --force -s - "$packer/MacOS/dvd-packer-gui"
    codesign --force -s - "$stage/InterDVD Packer.app"
    codesign --force -s - "$stage/Command line/dvd-packer-cli"
    for f in "$player/Frameworks/"*.dylib; do codesign --verify --strict "$f"; done
    verify_ffmpeg "$packer/Helpers/ffmpeg"
    verify_ffmpeg "$stage/Command line/ffmpeg"
    codesign --verify --deep --strict "$stage/InterDVD Player.app"
    codesign --verify --deep --strict "$stage/InterDVD Packer.app"
    codesign --verify --strict "$stage/Command line/dvd-packer-cli"

    ln -s /Applications "$stage/Applications"
    hdiutil create -volname "InterDVD $VERSION" -srcfolder "$stage" -ov -format UDZO \
        "$out/$name.dmg"
    echo "dmg: $out/$name.dmg"
}

single() {
    local slice=${1:?SLICE} out=${2:?OUT_DIR} arch
    arch=$(cat "$slice/ARCH")
    make_dmg "InterDVD-$VERSION-macos-$arch" "$slice/bin" "$slice/lib" "$slice/LIBRARIES.tsv" \
        "$slice/licences" "$slice/ffmpeg" "$out"
}

merge() {
    local arm=${1:?SLICE_ARM64} x86=${2:?SLICE_X86_64} out=${3:?OUT_DIR} kind n f
    [ "$(cat "$arm/ARCH")" = arm64 ] || die "$arm is not the arm64 slice"
    [ "$(cat "$x86/ARCH")" = x86_64 ] || die "$x86 is not the x86_64 slice"
    local uni="$WORK/universal"
    rm -rf "$uni" && mkdir -p "$uni"
    # The programs and libraries of the slices, and the FFmpeg programs, each joined with lipo.
    # Homebrew has other versions of some libraries on Intel, so their file names can differ. A
    # slice loads only the names it was linked with, so a library of one slice is copied as it is.
    for kind in bin lib ffmpeg/bin ffmpeg/lib; do
        mkdir -p "$uni/$kind"
        for f in "$arm/$kind"/*; do
            n=$(basename "$f")
            if [ ! -f "$x86/$kind/$n" ]; then
                [ "$kind" = lib ] || die "$kind/$n exists only in the arm64 slice"
                cp "$f" "$uni/$kind/"
                continue
            fi
            lipo -create "$f" "$x86/$kind/$n" -output "$uni/$kind/$n"
        done
        for f in "$x86/$kind"/*; do
            n=$(basename "$f")
            [ ! -e "$arm/$kind/$n" ] || continue
            [ "$kind" = lib ] || die "$kind/$n exists only in the x86_64 slice"
            cp "$f" "$uni/$kind/"
        done
    done
    cp -R "$arm/ffmpeg/licences" "$uni/ffmpeg/"
    # One row per library file, with both versions where the slices differ, and the licence
    # texts of every owner in either slice.
    awk -F'\t' -v OFS='\t' '
        FNR == 1 { slice++ }
        !($1 in owner) { order[++count] = $1; owner[$1] = $2 }
        $1 in owner && owner[$1] != $2 { print "owners of " $1 " differ" > "/dev/stderr"; exit bad = 1 }
        { version[$1, slice] = $3 }
        END {
            if (bad) exit 1
            for (i = 1; i <= count; i++) {
                n = order[i]; a = version[n, 1]; x = version[n, 2]
                if (a == x) v = a
                else if (x == "") v = a " (arm64)"
                else if (a == "") v = x " (x86_64)"
                else v = a " (arm64), " x " (x86_64)"
                print n, owner[n], v, "-"
            }
        }' "$arm/LIBRARIES.tsv" "$x86/LIBRARIES.tsv" >"$uni/LIBRARIES.tsv"
    mkdir -p "$uni/licences"
    cp -R "$x86/licences/." "$uni/licences/"
    cp -R "$arm/licences/." "$uni/licences/"
    make_dmg "InterDVD-$VERSION-macos-universal" "$uni/bin" "$uni/lib" "$uni/LIBRARIES.tsv" \
        "$uni/licences" "$uni/ffmpeg" "$out"
}

case "${1:-}" in
    slice) shift; slice "$@" ;;
    single) shift; single "$@" ;;
    merge) shift; merge "$@" ;;
    *) die "usage: make-macos-dmg.sh slice LIBMPV_PREFIX FFMPEG_PREFIX OUT_DIR | single SLICE OUT_DIR | merge SLICE_ARM64 SLICE_X86_64 OUT_DIR" ;;
esac
