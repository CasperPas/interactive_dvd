#!/usr/bin/env bash
# Builds the pinned LGPL 2.1+ FFmpeg bundle the InterDVD packages carry: ffmpeg, ffprobe and the
# shared libav*/libsw* libraries. The codec libraries are linked statically into libavcodec.
# FFmpeg is configured without --enable-gpl, --enable-nonfree or --enable-version3.
# Each bundle has licences/ with the licence and notice text of every library it contains.
#
# Usage:
#   tools/make-lgpl-ffmpeg.sh win64 PREFIX                 PREFIX/bin: ffmpeg.exe, ffprobe.exe, DLLs
#   tools/make-lgpl-ffmpeg.sh native PREFIX                this OS: Linux x86_64 (in the builder image) or macOS (host)
#   tools/make-lgpl-ffmpeg.sh source-archive OUT.tar.xz    pinned sources, build scripts, SHA256SUMS
#
# Pins and hashes: tools/ffmpeg-pins.sh. Builder images: tools/ffmpeg-win64.Dockerfile (Debian, win64)
# and tools/ffmpeg-linux.Dockerfile (Ubuntu 22.04, Linux x86_64: the AppImage must run on 22.04).
# win64 and Linux build inside the image (docker run on a Docker engine). The bundle comes back
# as PREFIX.tar and is extracted to PREFIX, except a Linux bundle on a Windows host: its libraries
# are symlinks, which a Windows host cannot create from a tar, so the tar is kept.
#
# Environment:
#   IDVD_FFMPEG_DOWNLOADS     verified source cache (default PREFIX/../ffmpeg-downloads)
#   IDVD_FFMPEG_WORK          macOS build tree (default PREFIX/../ffmpeg-build-native)
#   IDVD_FFMPEG_IMAGE         builder image tag (default idvd-ffmpeg-builder, or idvd-ffmpeg-builder-linux for native)
#   IDVD_FFMPEG_DOCKER_CONTEXT docker context to build in (default: the active context)
#   IDVD_FFMPEG_CPUS          whole CPUs the image build and the build container may use (default: no limit)
#   IDVD_FFMPEG_MEMORY        memory limit, e.g. 8g; swap is limited to the same value (default: no limit)
#   IDVD_FFMPEG_CPU_SHARES    relative CPU weight (default: docker's default)
#   IDVD_FFMPEG_FRESH=1       clean rebuild: removes the build-state volume (win64, Linux) or the macOS build folder first
#   (a changed pin or script rebuilds by itself; see build_key)
#   JOBS                      parallel make jobs (default: CPUs)
#
# Status: the win64 bundle was built from the pinned source archive and passed tools/check-lgpl-ffmpeg.sh.
# The Linux x86_64 bundle (Ubuntu 22.04 image) was built and run in containers (see docs/deployment-guide.md).
# The macOS path is desk-checked only: it has not been built or run.

set -euo pipefail

TOOLS=$(cd "$(dirname "$0")" && pwd)
. "$TOOLS/ffmpeg-pins.sh"

JOBS=${JOBS:-$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)}
MINGW=x86_64-w64-mingw32
LABEL=idvd-ffmpeg=1
DOCKER=(docker)
if [ -n "${IDVD_FFMPEG_DOCKER_CONTEXT:-}" ]; then DOCKER=(docker --context "$IDVD_FFMPEG_DOCKER_CONTEXT"); fi

# Resource limits for docker build (legacy builder flags) and docker run (--cpus), from the environment.
LIMITS=()
limit_flags() { # build|run
    LIMITS=()
    if [ -n "${IDVD_FFMPEG_CPUS:-}" ]; then
        if [ "$1" = build ]; then
            LIMITS+=(--cpu-period 100000 --cpu-quota $((IDVD_FFMPEG_CPUS * 100000)))
        else
            LIMITS+=(--cpus "$IDVD_FFMPEG_CPUS")
        fi
    fi
    if [ -n "${IDVD_FFMPEG_MEMORY:-}" ]; then
        LIMITS+=(--memory "$IDVD_FFMPEG_MEMORY" --memory-swap "$IDVD_FFMPEG_MEMORY")
    fi
    if [ -n "${IDVD_FFMPEG_CPU_SHARES:-}" ]; then
        LIMITS+=(--cpu-shares "$IDVD_FFMPEG_CPU_SHARES")
    fi
}

# ---------------------------------------------------------------- verified downloads

sha_of() { # file -> SHA-256 hex
    if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
    else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

fetch() { # url sha256 file: download once; a file whose hash differs is removed and refused
    local url=$1 sum=$2 file=$3
    if [ ! -f "$file" ]; then
        curl -fsSL --retry 3 -o "$file.part" "$url"
        mv "$file.part" "$file"
    fi
    if [ "$(sha_of "$file")" != "$sum" ]; then
        rm -f "$file"
        echo "SHA-256 mismatch for $file (pinned $sum); file removed" >&2
        return 1
    fi
}

verify_ffmpeg_signature() { # downloads-dir: gpg on the host; the signing key must be the pinned fingerprint
    local d=$1 home
    command -v gpg >/dev/null || { echo "gpg is needed to verify the FFmpeg signature" >&2; return 1; }
    home=$(mktemp -d)
    chmod 700 "$home"
    gpg --homedir "$home" --batch --import "$d/ffmpeg-devel.asc" 2>/dev/null
    if ! gpg --homedir "$home" --batch --with-colons --fingerprint | grep -q "^fpr:::::::::$FFMPEG_SIGNING_KEY:"; then
        echo "FFmpeg signing key in $d/ffmpeg-devel.asc is not $FFMPEG_SIGNING_KEY" >&2
        rm -rf "$home"; return 1
    fi
    if ! gpg --homedir "$home" --batch --status-fd 1 --verify "$d/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" \
            "$d/ffmpeg-$FFMPEG_VERSION.tar.xz" 2>/dev/null | grep -q "^\[GNUPG:\] VALIDSIG $FFMPEG_SIGNING_KEY "; then
        echo "FFmpeg $FFMPEG_VERSION signature does not verify" >&2
        rm -rf "$home"; return 1
    fi
    rm -rf "$home"
    echo "FFmpeg $FFMPEG_VERSION: PGP signature good (key $FFMPEG_SIGNING_KEY)"
}

# Every pinned archive into DIR (the FFmpeg signature is checked on the host only).
prepare_downloads() { # downloads-dir
    local d=$1
    mkdir -p "$d"
    fetch "$FFMPEG_URL" "$FFMPEG_SHA256" "$d/ffmpeg-$FFMPEG_VERSION.tar.xz"
    fetch "$FFMPEG_ASC_URL" "$FFMPEG_ASC_SHA256" "$d/ffmpeg-$FFMPEG_VERSION.tar.xz.asc"
    fetch "$FFMPEG_PQ_ASC_URL" "$FFMPEG_PQ_ASC_SHA256" "$d/ffmpeg-$FFMPEG_VERSION.tar.xz.pq.asc"
    fetch "$FFMPEG_KEY_URL" "$FFMPEG_KEY_SHA256" "$d/ffmpeg-devel.asc"
    fetch "$SVT_AV1_URL" "$SVT_AV1_SHA256" "$d/svt-av1-v$SVT_AV1_VERSION.tar.gz"
    fetch "$LIBVPX_URL" "$LIBVPX_SHA256" "$d/libvpx-v$LIBVPX_VERSION.tar.gz"
    fetch "$OPUS_URL" "$OPUS_SHA256" "$d/opus-$OPUS_VERSION.tar.gz"
    fetch "$NV_CODEC_HEADERS_URL" "$NV_CODEC_HEADERS_SHA256" "$d/nv-codec-headers-$NV_CODEC_HEADERS_VERSION.tar.gz"
    fetch "$AMF_URL" "$AMF_SHA256" "$d/amf-v$AMF_VERSION.tar.gz"
    fetch "$LIBVPL_URL" "$LIBVPL_SHA256" "$d/libvpl-v$LIBVPL_VERSION.tar.gz"
    fetch "$DAV1D_URL" "$DAV1D_SHA256" "$d/dav1d-$DAV1D_VERSION.tar.gz"
}

# Extracts the members of an archive whose names match the globs, without tar --wildcards (bsdtar
# on macOS does not take it). MODE is z (gzip) or J (xz); members are listed first and must match.
extract_matching() { # mode archive dest strip glob...
    local mode=$1 archive=$2 dest=$3 strip=$4 m g
    local members=()
    shift 4
    while IFS= read -r m; do
        case "$m" in */) continue ;; esac  # directory entries: tar extracts their files by name
        for g in "$@"; do
            case "$m" in $g) members+=("$m"); break ;; esac
        done
    done < <(tar -t${mode}f "$archive")
    if [ "${#members[@]}" -eq 0 ]; then
        echo "no member of $archive matches: $*" >&2
        return 1
    fi
    mkdir -p "$dest"
    tar -x${mode}f "$archive" -C "$dest" --strip-components="$strip" "${members[@]}"
}

# The AMF archive holds AMF-<v>/amf/public/include; only that folder is kept (as amf-include/).
extract_amf_headers() { # downloads-dir
    local d=$1 tmp
    [ -d "$d/amf-include/core" ] && return 0
    rm -rf "$d/amf-include"; tmp=$(mktemp -d "$d/amf-headers.XXXXXX")
    extract_matching z "$d/amf-v$AMF_VERSION.tar.gz" "$tmp" 0 '*/amf/public/include/*'
    mkdir -p "$d/amf-include"
    cp -R "$tmp"/*/amf/public/include/. "$d/amf-include/"
    rm -rf "$tmp"
}

# Licence and notice texts, copied from the pinned archives into downloads-dir/licences/ and
# shipped in every bundle under licences/. The nv-codec-headers notice is the MIT text in its headers.
extract_licences() { # downloads-dir
    local d=$1 l=$1/licences
    [ -f "$l/.complete" ] && return 0
    rm -rf "$l"; mkdir -p "$l"
    extract_matching J "$d/ffmpeg-$FFMPEG_VERSION.tar.xz" "$l/ffmpeg" 1 '*/COPYING.LGPLv2.1' '*/LICENSE.md'
    extract_matching z "$d/svt-av1-v$SVT_AV1_VERSION.tar.gz" "$l/svt-av1" 1 '*/LICENSE.md' '*/PATENTS.md'
    extract_matching z "$d/libvpx-v$LIBVPX_VERSION.tar.gz" "$l/libvpx" 1 '*/LICENSE' '*/PATENTS'
    extract_matching z "$d/opus-$OPUS_VERSION.tar.gz" "$l/libopus" 1 '*/COPYING'
    extract_matching z "$d/libvpl-v$LIBVPL_VERSION.tar.gz" "$l/libvpl" 1 '*/LICENSE'
    extract_matching z "$d/dav1d-$DAV1D_VERSION.tar.gz" "$l/dav1d" 1 '*/COPYING'
    extract_matching z "$d/amf-v$AMF_VERSION.tar.gz" "$l/amf" 1 '*/LICENSE.txt'
    extract_matching z "$d/nv-codec-headers-$NV_CODEC_HEADERS_VERSION.tar.gz" "$l/nv-codec-headers" 1 '*/include/ffnvcodec/*.h'
    # Each header starts with its own notice comment; the notices are gathered into one file.
    : > "$l/nv-codec-headers/NOTICE.txt"
    for h in "$l/nv-codec-headers/include/ffnvcodec"/*.h; do
        echo "== $(basename "$h")" >> "$l/nv-codec-headers/NOTICE.txt"
        awk '/^\/\*/ && !s {p=1; s=1} p {print} p && /\*\// {exit}' "$h" >> "$l/nv-codec-headers/NOTICE.txt"
        echo >> "$l/nv-codec-headers/NOTICE.txt"
    done
    rm -rf "$l/nv-codec-headers/include"
    touch "$l/.complete"
}

# ---------------------------------------------------------------- source archive (host)

# Archive layout: downloads/ (every pinned archive except AMF, whose headers are in amf-include/;
# licences; SHA256SUMS) and tools/ (these scripts).
# Extract with: tar -xJf ffmpeg-sources-<version>.tar.xz -C <dir>
make_source_archive() { # out.tar.xz
    local out=$1
    local dl=${IDVD_FFMPEG_DOWNLOADS:-$(dirname "$out")/ffmpeg-downloads}
    local stage; stage=$(mktemp -d "$(dirname "$out")/ffmpeg-sources-stage.XXXXXX")
    prepare_downloads "$dl"
    verify_ffmpeg_signature "$dl"
    extract_licences "$dl"
    extract_amf_headers "$dl"
    mkdir -p "$stage/downloads" "$stage/tools"
    # The AMF tarball is not archived: only its MIT headers are compiled, and they are listed in
    # SHA256SUMS. A build from the archive still fetches and hash-checks the tarball (prepare_downloads).
    cp -r "$dl"/ffmpeg-$FFMPEG_VERSION.tar.xz* "$dl"/ffmpeg-devel.asc "$dl"/svt-av1-v*.tar.gz "$dl"/libvpx-v*.tar.gz \
       "$dl"/opus-*.tar.gz "$dl"/nv-codec-headers-*.tar.gz "$dl"/libvpl-v*.tar.gz "$dl"/dav1d-*.tar.gz \
       "$dl/amf-include" "$dl/licences" "$stage/downloads/"
    cp "$TOOLS"/make-lgpl-ffmpeg.sh "$TOOLS"/ffmpeg-pins.sh "$TOOLS"/ffmpeg-win64.Dockerfile "$TOOLS"/ffmpeg-linux.Dockerfile \
       "$TOOLS"/check-lgpl-ffmpeg.sh "$TOOLS"/check-linux-glibc-baseline.sh "$stage/tools/"
    (cd "$stage" && find downloads tools -type f | sort | while IFS= read -r f; do
        printf '%s  %s\n' "$(sha_of "$f")" "$f"
     done > SHA256SUMS)
    tar -C "$stage" -cJf "$out" downloads tools SHA256SUMS
    rm -rf "$stage"
    echo "source archive: $out"
}

# ---------------------------------------------------------------- build (in the image, or on macOS)

# Build stamps: a build step is skipped only when its stamp exists, and a stamp's name holds this
# key, a hash of the pins, this script and the builder image's Dockerfile. A changed pin or script
# therefore rebuilds what it changes; an unchanged one is reused.
build_key() { # tools-dir
    cat "$1/ffmpeg-pins.sh" "$1/make-lgpl-ffmpeg.sh" "$1/ffmpeg-win64.Dockerfile" "$1/ffmpeg-linux.Dockerfile" |
        if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi | cut -c1-16
}

# The stamp file of build step NAME in DEPS for KEY.
stamp_path() { # deps key name
    echo "$1/.built-$3-$2"
}

build_bundle() { # target name downloads-dir work-dir prefix
    local target=$1 name=$2 dl=$3 work=$4 prefix=$5
    local deps=$work/deps src=$work/src hwdeps=0 key
    key=$(build_key "$TOOLS")
    # Hardware-encoder libraries (NVENC headers, libvpl) are built for Windows and Linux only.
    if [ "$target" = win64 ] || [ "$(uname -s)" != Darwin ]; then hwdeps=1; fi
    local cross="" cc=cc cxx=c++ libvpx_target
    local host_flags=() cmake_flags=() ffmpeg_target=() platform_flags=() ldflags=() libs=(-lstdc++) ff_env_ldflags= ff_env_ldexeflags=
    case "$target" in
        win64)
            cross=$MINGW-
            cc=$MINGW-gcc-posix; cxx=$MINGW-g++-posix
            host_flags=(--host=$MINGW)
            cat > "$work/toolchain-win64.cmake" <<EOF
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
set(CMAKE_C_COMPILER $cc)
set(CMAKE_CXX_COMPILER $cxx)
set(CMAKE_RC_COMPILER $MINGW-windres)
set(CMAKE_AR $MINGW-ar)
set(CMAKE_RANLIB $MINGW-ranlib)
set(CMAKE_FIND_ROOT_PATH /usr/$MINGW $deps)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
EOF
            cmake_flags=(-DCMAKE_TOOLCHAIN_FILE="$work/toolchain-win64.cmake")
            # pkg-config is the host tool: Debian ships no mingw wrapper. Only the bundle's .pc files are visible.
            ffmpeg_target=(--target-os=mingw64 --arch=x86_64 --cross-prefix=$cross --cc=$cc --cxx=$cxx --pkg-config=pkg-config)
            libvpx_target=x86_64-win64-gcc
            # Static runtime: no libgcc, libstdc++ or winpthread DLLs beside the programs.
            ldflags=(-static)
            platform_flags=(--enable-libvpl --enable-ffnvcodec --enable-nvenc --enable-amf
                            --enable-mediafoundation --enable-d3d11va --enable-dxva2)
            export PKG_CONFIG_LIBDIR="$deps/lib/pkgconfig"
            ;;
        native)
            if [ "$(uname -s)" = Darwin ]; then
                # The bundle is built for the host CPU (arm64 on Apple silicon, x86_64 on Intel).
                case "$(uname -m)" in
                    arm64) libvpx_target=arm64-darwin23-gcc ;;
                    x86_64) libvpx_target=x86_64-darwin23-gcc ;;
                    *) echo "unsupported macOS CPU $(uname -m)" >&2; return 1 ;;
                esac
                # libc++ is the macOS C++ runtime (libstdc++ does not exist there).
                libs=(-lc++)
                # Lowest macOS version the bundle runs on; the compiler reads it from the environment.
                export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0}
                # Only the bundle's .pc files: no Homebrew libraries (Homebrew's prefix is not searched).
                export PKG_CONFIG_LIBDIR="$deps/lib/pkgconfig"
                ldflags=(-Wl,-rpath,@loader_path/../lib)
                platform_flags=(--enable-videotoolbox --enable-audiotoolbox --install-name-dir=@rpath)
            else
                libvpx_target=x86_64-linux-gcc
                # configure expands $ in --extra-ldflags, so the relative rpaths go in through the
                # environment (configure writes LDFLAGS and LDEXEFLAGS to config.mak unexpanded).
                # make expands the shared-library link flags twice (LDFLAGS) and the program link
                # flags once (LDEXEFLAGS), so $ORIGIN needs four and two dollar signs. The single
                # quotes keep the shell from expanding it.
                ff_env_ldflags="-Wl,-rpath,'\$\$\$\$ORIGIN/../lib:\$\$\$\$ORIGIN'"
                ff_env_ldexeflags="-Wl,-rpath,'\$\$ORIGIN/../lib:\$\$ORIGIN'"
                # VAAPI is left out on purpose: libva and libdrm would be host libraries that a system
                # without them cannot start the bundle with. Hardware encoding here is NVENC and QSV.
                platform_flags=(--enable-libvpl --enable-ffnvcodec --enable-nvenc)
            fi
            ;;
        *) echo "unknown target $target" >&2; return 1 ;;
    esac

    export PKG_CONFIG_PATH="$deps/lib/pkgconfig:$deps/lib64/pkgconfig"
    mkdir -p "$deps" "$src"
    stamp_of() { stamp_path "$deps" "$key" "$1"; }
    unpack() { # archive dir: a fresh source tree under src/
        rm -rf "$src/$2"; mkdir -p "$src/$2"
        tar -xf "$dl/$1" -C "$src/$2" --strip-components=1
    }

    echo "== nv-codec-headers $NV_CODEC_HEADERS_VERSION"
    if [ "$hwdeps" = 1 ] && [ ! -f "$(stamp_of nv)" ]; then
        unpack "nv-codec-headers-$NV_CODEC_HEADERS_VERSION.tar.gz" nv
        make -C "$src/nv" install PREFIX="$deps" >/dev/null
        touch "$(stamp_of nv)"
    fi

    if [ "$target" = win64 ]; then
        echo "== AMF headers $AMF_VERSION"
        mkdir -p "$deps/include/AMF"
        cp -r "$dl/amf-include/." "$deps/include/AMF/"
    fi

    echo "== libopus $OPUS_VERSION"
    if [ ! -f "$(stamp_of opus)" ]; then
        unpack "opus-$OPUS_VERSION.tar.gz" opus
        (cd "$src/opus" && ./configure ${host_flags[@]+"${host_flags[@]}"} --prefix="$deps" \
            --disable-shared --enable-static --with-pic --disable-doc --disable-extra-programs \
            && make -j"$JOBS" && make install)
        touch "$(stamp_of opus)"
    fi

    echo "== libvpx $LIBVPX_VERSION"
    if [ ! -f "$(stamp_of vpx)" ]; then
        unpack "libvpx-v$LIBVPX_VERSION.tar.gz" vpx
        (cd "$src/vpx" && CROSS=$cross ./configure --target=$libvpx_target --prefix="$deps" \
            --disable-shared --enable-static --enable-pic --enable-vp9 --enable-vp9-highbitdepth \
            --disable-examples --disable-tools --disable-docs --disable-unit-tests \
            && make -j"$JOBS" && make install)
        touch "$(stamp_of vpx)"
    fi

    echo "== SVT-AV1 $SVT_AV1_VERSION"
    if [ ! -f "$(stamp_of svt)" ]; then
        unpack "svt-av1-v$SVT_AV1_VERSION.tar.gz" svt
        cmake -S "$src/svt" -B "$src/svt/build" -G Ninja ${cmake_flags[@]+"${cmake_flags[@]}"} \
            -DCMAKE_INSTALL_PREFIX="$deps" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
            -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DBUILD_APPS=OFF -DBUILD_DEC=OFF -DBUILD_TESTING=OFF
        cmake --build "$src/svt/build" -j"$JOBS" && cmake --install "$src/svt/build"
        touch "$(stamp_of svt)"
    fi

    echo "== libvpl $LIBVPL_VERSION"
    if [ "$hwdeps" = 1 ] && [ ! -f "$(stamp_of vpl)" ]; then
        unpack "libvpl-v$LIBVPL_VERSION.tar.gz" vpl
        cmake -S "$src/vpl" -B "$src/vpl/build" -G Ninja ${cmake_flags[@]+"${cmake_flags[@]}"} \
            -DCMAKE_INSTALL_PREFIX="$deps" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
            -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DBUILD_TESTS=OFF -DBUILD_EXAMPLES=OFF \
            -DINSTALL_EXAMPLES=OFF -DBUILD_EXPERIMENTAL=OFF
        cmake --build "$src/vpl/build" -j"$JOBS" && cmake --install "$src/vpl/build"
        touch "$(stamp_of vpl)"
    fi

    echo "== dav1d $DAV1D_VERSION"
    if [ ! -f "$(stamp_of dav1d)" ]; then
        unpack "dav1d-$DAV1D_VERSION.tar.gz" dav1d
        local meson_cross=()
        if [ "$target" = win64 ]; then
            # Cross file: mingw tools and the Windows system type. Static library, so it links into libavcodec.
            cat > "$work/meson-win64.txt" <<EOF
[binaries]
c = '$cc'
cpp = '$cxx'
ar = '$MINGW-ar'
strip = '$MINGW-strip'
windres = '$MINGW-windres'
nasm = 'nasm'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
EOF
            meson_cross=(--cross-file "$work/meson-win64.txt")
        fi
        meson setup "$src/dav1d/build" "$src/dav1d" ${meson_cross[@]+"${meson_cross[@]}"} \
            --prefix="$deps" --libdir=lib --buildtype=release --default-library=static -Db_staticpic=true \
            -Denable_tools=false -Denable_tests=false
        ninja -C "$src/dav1d/build" && meson install -C "$src/dav1d/build"
        touch "$(stamp_of dav1d)"
    fi

    echo "== FFmpeg $FFMPEG_VERSION ($name)"
    local ff=$src/ffmpeg
    if [ ! -f "$(stamp_of ffmpeg)" ]; then
        # The install tree of an earlier build (other pins or flags) must not survive into this one.
        rm -rf "$prefix"
        unpack "ffmpeg-$FFMPEG_VERSION.tar.xz" ffmpeg
        (cd "$ff" && LDFLAGS="$ff_env_ldflags" LDEXEFLAGS="$ff_env_ldexeflags" ./configure --prefix="$prefix" \
            --enable-shared --disable-static --disable-autodetect --disable-network \
            --disable-doc --disable-debug --disable-ffplay \
            --enable-libsvtav1 --enable-libvpx --enable-libopus --enable-libdav1d \
            ${ffmpeg_target[@]+"${ffmpeg_target[@]}"} ${platform_flags[@]+"${platform_flags[@]}"} \
            --pkg-config-flags=--static \
            --extra-cflags="-I$deps/include" \
            --extra-ldflags="-L$deps/lib ${ldflags[*]}" \
            --extra-libs="${libs[*]}" \
            && make -j"$JOBS" && make install)
        # Refuse a GPL, nonfree or version 3 configuration.
        if grep -qE '^#define CONFIG_(GPL|NONFREE|VERSION3) 1' "$ff/config.h"; then
            echo "FFmpeg configured as GPL, nonfree or version 3; refusing" >&2
            return 1
        fi
        touch "$(stamp_of ffmpeg)"
    elif [ ! -d "$prefix/bin" ]; then
        # Built in an earlier run; the build state persists in the volume but the install tree does not.
        (cd "$ff" && make install)
    fi
    # Runtime files only: programs and shared libraries. No headers, static or import libraries,
    # pkg-config files or man pages.
    rm -rf "$prefix/include" "$prefix/lib/pkgconfig" "$prefix/share/man"
    find "$prefix" \( -name '*.a' -o -name '*.dll.a' -o -name '*.def' -o -name '*.exp' \) -delete
    if [ "$target" = win64 ]; then
        rm -rf "$prefix/lib"
    fi
    # The licence and notice texts travel with the libraries.
    rm -rf "$prefix/licences"; mkdir -p "$prefix/licences"
    cp -R "$dl/licences/." "$prefix/licences/"
}

# ---------------------------------------------------------------- host: stage inputs, run the image

build_in_image() { # target prefix downloads-dir
    local target=$1 prefix=$2 dl=$3 name b vol
    name=$(basename "$prefix")
    b=$(basename "$dl")
    prepare_downloads "$dl"
    verify_ffmpeg_signature "$dl"
    extract_licences "$dl"
    [ "$target" = win64 ] && extract_amf_headers "$dl" || true

    # Each target has its own image: win64 on Debian (unchanged), Linux on Ubuntu 22.04.
    local image dockerfile base_args=()
    if [ "$target" = win64 ]; then
        image=${IDVD_FFMPEG_IMAGE:-idvd-ffmpeg-builder}
        dockerfile=ffmpeg-win64.Dockerfile
        base_args=(--build-arg DEBIAN_IMAGE_DIGEST="$DEBIAN_IMAGE_DIGEST" --build-arg DEBIAN_SNAPSHOT="$DEBIAN_SNAPSHOT")
    else
        image=${IDVD_FFMPEG_IMAGE:-idvd-ffmpeg-builder-linux}
        dockerfile=ffmpeg-linux.Dockerfile
        base_args=(--build-arg UBUNTU_IMAGE_DIGEST="$UBUNTU_IMAGE_DIGEST" --build-arg UBUNTU_SNAPSHOT="$UBUNTU_SNAPSHOT")
    fi

    limit_flags build
    echo "== builder image $image ($dockerfile)"
    "${DOCKER[@]}" build --quiet --label "$LABEL" ${LIMITS[@]+"${LIMITS[@]}"} \
        ${base_args[@]+"${base_args[@]}"} \
        -f "$TOOLS/$dockerfile" -t "$image" "$TOOLS" >/dev/null

    # The container receives the verified sources it reads (not the full AMF archive), the AMF
    # headers, the licences and the scripts. Build state persists in a named volume for rebuilds.
    vol="idvd-ffmpeg-work-$target"
    if [ "${IDVD_FFMPEG_FRESH:-}" = 1 ]; then "${DOCKER[@]}" volume rm -f "$vol" >/dev/null; fi
    "${DOCKER[@]}" volume create --label "$LABEL" "$vol" >/dev/null
    limit_flags run
    echo "== build $target in $image (volume $vol)"
    # The AMF headers exist only for win64 (extract_amf_headers), so only that target sends them.
    local amf_member=()
    if [ "$target" = win64 ]; then amf_member=("$b/amf-include"); fi
    tar -C "$(dirname "$dl")" --transform "s,^$b/,downloads/," -cf - \
        "$b/ffmpeg-$FFMPEG_VERSION.tar.xz" "$b/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" \
        "$b/ffmpeg-$FFMPEG_VERSION.tar.xz.pq.asc" "$b/ffmpeg-devel.asc" \
        "$b/svt-av1-v$SVT_AV1_VERSION.tar.gz" "$b/libvpx-v$LIBVPX_VERSION.tar.gz" \
        "$b/opus-$OPUS_VERSION.tar.gz" "$b/nv-codec-headers-$NV_CODEC_HEADERS_VERSION.tar.gz" \
        "$b/libvpl-v$LIBVPL_VERSION.tar.gz" "$b/dav1d-$DAV1D_VERSION.tar.gz" ${amf_member[@]+"${amf_member[@]}"} "$b/licences" \
        -C "$TOOLS/.." tools/make-lgpl-ffmpeg.sh tools/ffmpeg-pins.sh tools/ffmpeg-win64.Dockerfile \
        tools/ffmpeg-linux.Dockerfile tools/check-lgpl-ffmpeg.sh tools/check-linux-glibc-baseline.sh \
      | "${DOCKER[@]}" run --rm -i --name "idvd-ffmpeg-build-$target" --label "$LABEL" ${LIMITS[@]+"${LIMITS[@]}"} \
          -v "$vol:/work/build" -e IDVD_FFMPEG_IN_CONTAINER=1 -e JOBS="$JOBS" \
          "$image" sh -c "set -e; mkdir -p /work/in /work/out; tar -C /work/in -xf -; \
            bash /work/in/tools/make-lgpl-ffmpeg.sh $target /work/out/$name >&2; \
            tar -C /work/out -cf - $name" > "$prefix.tar.part"
    mv "$prefix.tar.part" "$prefix.tar"
    echo "bundle tar: $prefix.tar"
}

# Inside the builder image: sources in /work/in, build state in /work/build, result in /work/out.
# The image's stdout is the bundle tar, so every build step writes to stderr (see build_in_image).
in_container() { # target prefix
    local target=$1 prefix=$2
    build_bundle "$target" "$(basename "$prefix")" /work/in/downloads /work/build "$prefix"
    if [ "$target" = win64 ]; then
        # Wine-free: the programs cannot run in Linux, so the image checks only the DLL imports.
        bash /work/in/tools/check-lgpl-ffmpeg.sh --platform win64 --libraries-only "$prefix/bin"
    else
        bash /work/in/tools/check-lgpl-ffmpeg.sh --platform linux "$prefix/bin"
    fi
}

main() {
    TARGET=${1:?usage: make-lgpl-ffmpeg.sh win64|native PREFIX | source-archive OUT.tar.xz}
    case "$TARGET" in
        source-archive)
            make_source_archive "$(cd "$(dirname "${2:?usage: make-lgpl-ffmpeg.sh source-archive OUT.tar.xz}")" && pwd)/$(basename "$2")"
            return ;;
        win64|native) ;;
        *) echo "unknown target $TARGET (win64, native or source-archive)" >&2; return 1 ;;
    esac

    local prefix=${2:?usage: make-lgpl-ffmpeg.sh win64|native PREFIX}
    mkdir -p "$(dirname "$prefix")"
    prefix=$(cd "$(dirname "$prefix")" && pwd)/$(basename "$prefix")
    local parent; parent=$(dirname "$prefix")

    if [ -n "${IDVD_FFMPEG_IN_CONTAINER:-}" ]; then
        in_container "$TARGET" "$prefix"
        return
    fi

    local host_os; host_os=$(uname -s)
    local dl=${IDVD_FFMPEG_DOWNLOADS:-$parent/ffmpeg-downloads}
    if [ "$TARGET" = win64 ] || [ "$host_os" != Darwin ]; then
        command -v docker >/dev/null || { echo "docker is needed for the $TARGET bundle" >&2; return 1; }
        build_in_image "$TARGET" "$prefix" "$dl"
        if [ "$TARGET" = win64 ] || [ "$host_os" = Linux ]; then
            rm -rf "$prefix"
            tar -C "$parent" -xf "$prefix.tar"
            echo "bundle: $prefix"
        else
            echo "bundle kept as $prefix.tar (a Windows host cannot create the symlinks of a Linux bundle)"
        fi
        if [ "$TARGET" = win64 ]; then
            # The programs run only on Windows: there the test encodes run here. Elsewhere (the
            # Linux CI runner) the image checked the DLL imports; tools/make-windows-packages.ps1
            # runs the full check on the Windows host before the bundle is packaged.
            case "$host_os" in
                MINGW* | MSYS* | CYGWIN*)
                    bash "$TOOLS/check-lgpl-ffmpeg.sh" --platform win64 --skip-library-check "$prefix/bin" ;;
                *) echo "win64 programs run on Windows only: the full check runs in make-windows-packages.ps1" ;;
            esac
        fi
        return
    fi

    # macOS: built on the host with Homebrew build tools. Not verified (no Mac here).
    local work=${IDVD_FFMPEG_WORK:-$parent/ffmpeg-build-native}
    if [ "${IDVD_FFMPEG_FRESH:-}" = 1 ]; then rm -rf "$work"; fi
    prepare_downloads "$dl"
    verify_ffmpeg_signature "$dl"
    extract_licences "$dl"
    mkdir -p "$work"
    build_bundle native "$(basename "$prefix")" "$dl" "$work" "$prefix"
    bash "$TOOLS/check-lgpl-ffmpeg.sh" --platform macos "$prefix/bin"
    echo "bundle: $prefix"
}

# The stamp test sources this file to reach build_key and stamp_path without a build.
if [ -z "${IDVD_FFMPEG_TEST_NO_MAIN:-}" ]; then
    main "$@"
fi
