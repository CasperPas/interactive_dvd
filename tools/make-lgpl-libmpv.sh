#!/usr/bin/env bash
# Compiles an LGPL libmpv for macOS or Linux (the Windows DLL is downloaded by
# tools/fetch-libmpv.ps1 instead): FFmpeg configured without --enable-gpl and
# --enable-nonfree, libplacebo, and mpv configured with -Dgpl=false -Dlibmpv=true.
# Every source is pinned by version and SHA-256. The result is a shared library
# (libmpv.2.dylib / libmpv.so.2) plus the FFmpeg and libplacebo shared libraries it
# needs, installed into PREFIX; the packaging scripts copy them next to the programs.
#
# Status: built on macOS (Apple silicon, Homebrew build dependencies). Not yet run on Linux;
# the release workflow runs it.
#
# Usage: tools/make-lgpl-libmpv.sh PREFIX
# Needs: a C compiler, meson, ninja, nasm, pkg-config, python3 with jinja2 (libplacebo),
# curl, git, plus libass and its font libraries (Homebrew: libass; apt: libass-dev), and
# dav1d (Homebrew: dav1d; apt: libdav1d-dev), the software AV1 decoder that archival-av1 discs need.
# FFmpeg is configured with --enable-version3 so that, like the Windows build, it is
# LGPL 3; the notice files shipped with the packages say so.

set -euo pipefail

PREFIX=${1:?usage: make-lgpl-libmpv.sh PREFIX}
mkdir -p "$PREFIX"
PREFIX=$(cd "$PREFIX" && pwd)
WORK=${IDVD_LIBMPV_WORK:-"$PREFIX/../libmpv-src"}
mkdir -p "$WORK"
WORK=$(cd "$WORK" && pwd)
JOBS=${JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)}

FFMPEG_VERSION=7.1.1
FFMPEG_SHA256=733984395e0dbbe5c046abda2dc49a5544e7e0e1e2366bba849222ae9e3a03b1
MPV_VERSION=0.42.0
MPV_SHA256=bcfebbfa2b65a6d88dc97ea18117831072373e38b5785a2afb874ed4df5070dd
# mpv 0.42 needs libplacebo >= 7.387.0
LIBPLACEBO_VERSION=v7.387.0

export PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig:${PKG_CONFIG_PATH:-}"

fetch() { # url sha256 file
    local url=$1 sum=$2 file=$WORK/$3
    [ -f "$file" ] || curl -fsSL --retry 3 -o "$file" "$url"
    if command -v sha256sum >/dev/null; then
        echo "$sum  $file" | sha256sum -c -
    else
        echo "$sum  $file" | shasum -a 256 -c -
    fi
}

echo "== FFmpeg $FFMPEG_VERSION (LGPL)"
fetch "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" "$FFMPEG_SHA256" ffmpeg.tar.xz
rm -rf "$WORK/ffmpeg" && mkdir "$WORK/ffmpeg"
tar -xJf "$WORK/ffmpeg.tar.xz" -C "$WORK/ffmpeg" --strip-components=1
platform_flags=()
if [ "$(uname)" = Darwin ]; then
    platform_flags=(--enable-videotoolbox --enable-audiotoolbox)
fi
(
    cd "$WORK/ffmpeg"
    ./configure --prefix="$PREFIX" --enable-shared --disable-static \
        --enable-version3 --disable-programs --disable-doc --disable-debug \
        --disable-autodetect --enable-zlib --enable-libdav1d ${platform_flags[@]+"${platform_flags[@]}"}
    # Refuse a GPL or non-free configuration.
    if grep -E '^#define CONFIG_(GPL|NONFREE) 1' config.h; then
        echo "FFmpeg configured as GPL or non-free; refusing" >&2
        exit 1
    fi
    make -j"$JOBS"
    make install
)

echo "== libplacebo $LIBPLACEBO_VERSION"
rm -rf "$WORK/libplacebo"
git clone --depth 1 --branch "$LIBPLACEBO_VERSION" --recurse-submodules --shallow-submodules \
    https://code.videolan.org/videolan/libplacebo.git "$WORK/libplacebo"
(
    cd "$WORK/libplacebo"
    meson setup out --prefix="$PREFIX" --libdir=lib --buildtype=release \
        -Dvulkan=disabled -Dshaderc=disabled -Dglslang=disabled -Dlcms=disabled \
        -Dd3d11=disabled -Ddemos=false -Dtests=false
    meson install -C out
)

echo "== mpv $MPV_VERSION (libmpv, -Dgpl=false)"
fetch "https://github.com/mpv-player/mpv/archive/refs/tags/v$MPV_VERSION.tar.gz" "$MPV_SHA256" mpv.tar.gz
rm -rf "$WORK/mpv" && mkdir "$WORK/mpv"
tar -xzf "$WORK/mpv.tar.gz" -C "$WORK/mpv" --strip-components=1
(
    cd "$WORK/mpv"
    if [ "$(uname)" = Darwin ]; then
        # mpv 0.42 names MetalLayer in osdep/mac view code, but meson compiles that class only
        # with Vulkan, which this build leaves out (libplacebo without Vulkan). The branch
        # is dead here (the view's layer is always the OpenGL layer), so it is removed. Fail
        # if the text is not as expected rather than building a different view.
        # This patch is the modification named in packaging/LIBMPV-SOURCE-unix.txt.
        perl -0pi -e 's/        if let metalLayer = layer as\? MetalLayer \{\n            return !metalLayer\.isOpaque\n        \}\n\n        return true\n/        return true\n/' video/out/mac/view.swift
        if grep -q 'MetalLayer' video/out/mac/view.swift; then
            echo "mpv view.swift: MetalLayer patch did not apply" >&2
            exit 1
        fi
    fi
    # On every platform, a track switch makes mpv set ds->refreshing on each selected
    # stream (a demuxer refresh seek). A seek that arrives before that refresh has run
    # does not clear the flag on a local file (no seekable cache), so the packet at the
    # seek position, the keyframe, is dropped and HEVC decoding starts from a non-keyframe
    # ("Could not find ref with POC 0"). queue_seek() clears the flags before it seeks.
    # This patch is the modification named in packaging/LIBMPV-SOURCE-unix.txt; the
    # anchor must occur exactly once so that the patch applies exactly once.
    anchor='^    clear_reader_state\(in, clear_back_state\);$'
    if [ "$(grep -cE "$anchor" demux/demux.c)" != 1 ]; then
        echo "mpv demux.c: queue_seek anchor not found exactly once" >&2
        exit 1
    fi
    perl -0pi -e 's/(    clear_reader_state\(in, clear_back_state\);\n)(\n    in->blocked = block;)/$1    for (int n = 0; n < in->num_streams; n++)\n        in->streams[n]->ds->refreshing = false;\n$2/' demux/demux.c
    if [ "$(grep -c 'in->streams\[n\]->ds->refreshing = false;' demux/demux.c)" != 1 ]; then
        echo "mpv demux.c: refreshing patch did not apply exactly once" >&2
        exit 1
    fi
    # rubberband is GPL-licensed and mpv does not gate it on -Dgpl, so it is switched off.
    # The other optional libraries are switched off explicitly: meson would otherwise
    # link whatever Homebrew provides, and the packages must not depend on /opt/homebrew
    # (libass stays: the subtitle renderer).
    # On Linux, VAAPI is off: mpv would link the host's libva, and a system without libva could not
    # start the player (the AppImage carries no libva). macOS has no VAAPI, so the option is Linux-only.
    platform_options=()
    if [ "$(uname)" != Darwin ]; then platform_options=(-Dvaapi=disabled); fi
    meson setup out --prefix="$PREFIX" --libdir=lib --buildtype=release \
        -Dgpl=false -Dlibmpv=true -Dcplayer=false -Dtests=false \
        -Drubberband=disabled -Dlibbluray=disabled -Dlcms2=disabled -Dzimg=disabled \
        -Djpeg=disabled -Dlibarchive=disabled -Duchardet=disabled -Dsubrandr=disabled \
        -Dcdda=disabled -Ddvdnav=disabled -Ddvda=disabled -Dvapoursynth=disabled \
        -Dmanpage-build=disabled -Dlua=disabled -Djavascript=disabled \
        ${platform_options[@]+"${platform_options[@]}"}
    meson install -C out
)

case "$(uname)" in
    Darwin) lib="$PREFIX/lib/libmpv.2.dylib" ;;
    *) lib="$PREFIX/lib/libmpv.so.2" ;;
esac
[ -e "$lib" ] || { echo "libmpv not produced at $lib" >&2; exit 1; }
# mpv prints its configuration into the library; check -Dgpl=false is there.
if ! grep -q -- '-Dgpl=false' <<<"$(strings "$lib")"; then
    echo "warning: -Dgpl=false not found in $lib strings" >&2
fi
echo "libmpv: $lib"
