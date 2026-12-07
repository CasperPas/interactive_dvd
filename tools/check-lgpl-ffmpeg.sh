#!/usr/bin/env bash
# Checks an FFmpeg bundle before it is packaged: the licence and configuration reported by the
# programs, the licence texts shipped beside them, the parts the packer needs, a software encode
# per encoder, and the libraries the programs load (only the bundle or, on Linux, the C/C++ runtime
# and no symbol newer than Ubuntu 22.04). Exits 1 and names each failed check.
#
# Usage: tools/check-lgpl-ffmpeg.sh --platform win64|linux|macos [--skip-library-check|--libraries-only] BIN_DIR
#   BIN_DIR holds ffmpeg and ffprobe (ffmpeg.exe and ffprobe.exe on Windows); the bundle root is its parent.
#   --skip-library-check: no objdump/ldd/otool for the bundle on this host; the check says so.
#   --libraries-only: only the library check. Used for win64 inside the Linux builder image, where
#   the Windows programs cannot run (their DLL imports are read with objdump).
#
# Scripts are bash 3.2 compatible (macOS /bin/bash). macOS: not verified (no Mac here).

set -u

HERE=$(cd "$(dirname "$0")" && pwd)
platform=
skip_libs=0
libs_only=0
bin=
while [ $# -gt 0 ]; do
    case $1 in
        --platform) platform=${2:?--platform needs a value}; shift 2 ;;
        --skip-library-check) skip_libs=1; shift ;;
        --libraries-only) libs_only=1; shift ;;
        *) bin=$1; shift ;;
    esac
done
case "$platform" in win64|linux|macos) ;; *) echo "usage: --platform win64|linux|macos BIN_DIR" >&2; exit 2 ;; esac
[ -n "$bin" ] && [ -d "$bin" ] || { echo "BIN_DIR not found: $bin" >&2; exit 2; }

if [ "$platform" = win64 ]; then ext=.exe; else ext=; fi
ffmpeg=$bin/ffmpeg$ext
ffprobe=$bin/ffprobe$ext
root=$(cd "$bin/.." && pwd)
fails=0

pass() { echo "ok:   $*"; }
fail() { echo "FAIL: $*"; fails=$((fails + 1)); }

# Names in the first column of an `ffmpeg -<list>` table (comma-separated names split apart).
names_of() { # list-option
    "$ffmpeg" -hide_banner "$1" 2>/dev/null | awk 'NF >= 2 && $1 ~ /^[A-Z.]+$/ {print $2}' | tr ',' '\n'
}

# Libraries each program and bundled library loads must resolve to the bundle or the system.
check_libraries() {
    if [ "$skip_libs" = 1 ]; then
        echo "skip: library check (--skip-library-check)"
        return 0
    fi
    local libs_ok=1 f line path dll lower objdump_cmd skip_dll_check=0
    case "$platform" in
        linux)
            # The bundle's own libraries, and from the system only the C and C++ runtime that every
            # Ubuntu 22.04 desktop has. Any other system library (libva, libdrm, ...) would stop the
            # bundle from starting on a system without it, so it is refused here.
            local bundle_lib system_runtime
            system_runtime=" libc.so.6 libm.so.6 libdl.so.2 libpthread.so.0 librt.so.1 libgcc_s.so.1 libstdc++.so.6 "
            bundle_lib=$(cd "$root/lib" 2>/dev/null && pwd -P || echo /nonexistent)
            for f in "$bin"/ffmpeg "$bin"/ffprobe "$root"/lib/lib*.so*; do
                [ -e "$f" ] || continue
                while IFS= read -r line; do
                    case "$line" in
                        *"not found"*) echo "  $f: $line"; libs_ok=0 ;;
                        *"=>"*)
                            soname=$(awk '{ print $1 }' <<<"$line")
                            path=$(sed -E 's/.*=> ([^ ]+).*/\1/' <<<"$line")
                            # Compare the resolved folder: ldd prints paths such as bin/../lib/x.
                            folder=$(cd "$(dirname "$path")" 2>/dev/null && pwd -P || echo "$path")
                            case "$folder" in
                                "$bundle_lib") ;;
                                /lib|/lib/*|/lib64|/lib64/*|/usr/lib|/usr/lib/*|/usr/lib64|/usr/lib64/*)
                                    case "$system_runtime" in
                                        *" $soname "*) ;;
                                        *) echo "  $f: $soname from $path is not in the base system runtime"; libs_ok=0 ;;
                                    esac ;;
                                *) echo "  $f: $path"; libs_ok=0 ;;
                            esac ;;
                    esac
                done < <(ldd "$f" 2>&1)
            done
            # Symbol versions newer than Ubuntu 22.04 (glibc 2.35, libstdc++ 3.4.30) would fail there.
            if [ -d "$root/lib" ] && ! bash "$HERE/check-linux-glibc-baseline.sh" "$bin" "$root/lib"; then
                libs_ok=0
            fi ;;
        macos)
            for f in "$bin"/ffmpeg "$bin"/ffprobe "$root"/lib/lib*.dylib; do
                [ -e "$f" ] || continue
                while IFS= read -r path; do
                    case "$path" in
                        @rpath/*|@loader_path/*|@executable_path/*|/usr/lib/*|/System/*) ;;
                        *) echo "  $f: $path"; libs_ok=0 ;;
                    esac
                done < <(otool -L "$f" | tail -n +2 | sed -E 's/^[[:space:]]+//; s/ \(compat.*//; s/ \(.*//')
            done ;;
        win64)
            objdump_cmd=$(command -v x86_64-w64-mingw32-objdump || command -v objdump || true)
            if [ -z "$objdump_cmd" ]; then
                # Not a failure: Windows hosts have no objdump. The DLL import check still runs
                # wherever objdump exists (the builder image has it), and the packages say so.
                echo "skip: DLL import check (no objdump on this host; the builder image runs it)"
                skip_dll_check=1
            else
                for f in "$bin"/*.exe "$bin"/*.dll; do
                    [ -e "$f" ] || continue
                    while IFS= read -r dll; do
                        lower=$(tr 'A-Z' 'a-z' <<<"$dll")
                        if [ -f "$bin/$dll" ] || [ -f "$bin/$lower" ]; then continue; fi
                        case "$lower" in
                            api-ms-win-*|ext-ms-*) continue ;;
                            kernel32.dll|user32.dll|advapi32.dll|shell32.dll|ole32.dll|oleaut32.dll|\
                            bcrypt.dll|bcryptprimitives.dll|ws2_32.dll|msvcrt.dll|ucrtbase.dll|ntdll.dll|\
                            gdi32.dll|setupapi.dll|shlwapi.dll|winmm.dll|secur32.dll|crypt32.dll|\
                            d3d11.dll|dxgi.dll|dxva2.dll|mfplat.dll|mfuuid.dll|strmiids.dll|\
                            iphlpapi.dll|psapi.dll|imm32.dll|comdlg32.dll|version.dll|\
                            mfreadwrite.dll|mf.dll|propsys.dll|cfgmgr32.dll|dbghelp.dll|avicap32.dll) continue ;;
                        esac
                        echo "  $(basename "$f"): $dll"; libs_ok=0
                    done < <("$objdump_cmd" -p "$f" | sed -n 's/^[[:space:]]*DLL Name: //p')
                done
            fi ;;
    esac
    if [ "$skip_dll_check" = 1 ]; then return 0; fi
    if [ "$libs_ok" = 1 ]; then pass "libraries resolve only to the bundle or the system"
    else fail "libraries outside the bundle and the system (listed above)"; fi
}

if [ "$libs_only" = 1 ]; then
    check_libraries
    if [ "$fails" -eq 0 ]; then echo "PASS: library check $bin ($platform)"; exit 0; fi
    echo "FAILED: library check $bin ($platform)"; exit 1
fi

[ -x "$ffmpeg" ] || [ -f "$ffmpeg" ] || { fail "ffmpeg not found in $bin"; exit 1; }
[ -f "$ffprobe" ] || fail "ffprobe not found in $bin"

# Licence and configuration.
buildconf=$("$ffmpeg" -hide_banner -buildconf 2>&1)
if grep -qE -- '--enable-(gpl|nonfree|version3)( |$)' <<<"$buildconf"; then
    fail "configured with a forbidden flag: $(grep -oE -- '--enable-(gpl|nonfree|version3)' <<<"$buildconf" | sort -u | tr '\n' ' ')"
else
    pass "-buildconf has no --enable-gpl, --enable-nonfree or --enable-version3"
fi
if grep -qE -- '--enable-(libx264|libx265|libxvid|libvidstab|librubberband)( |$)' <<<"$buildconf"; then
    fail "configured with a library that is GPL-only"
fi
licence=$("$ffmpeg" -hide_banner -L 2>&1)
if grep -q 'Lesser General Public' <<<"$licence" && grep -q 'version 2.1' <<<"$licence" \
   && ! grep -q 'General Public License version 3\|GNU General Public License' <<<"$licence"; then
    pass "-L reports LGPL 2.1 or later"
else
    fail "-L does not report LGPL 2.1 or later"
fi

# Licence texts shipped with the bundle.
licence_files="ffmpeg/COPYING.LGPLv2.1 svt-av1/LICENSE.md svt-av1/PATENTS.md libvpx/LICENSE libvpx/PATENTS
libopus/COPYING libvpl/LICENSE amf/LICENSE.txt nv-codec-headers/NOTICE.txt dav1d/COPYING"
missing_licences=
for f in $licence_files; do [ -f "$root/licences/$f" ] || missing_licences="$missing_licences $f"; done
if [ -z "$missing_licences" ]; then pass "licences/ has every licence and notice text"
else fail "licences/ missing:$missing_licences"; fi

# Parts the packer uses.
have() { # kind name (kind: demuxers|muxers|encoders|decoders|filters)
    local list
    case "$1" in
        demuxers) list=-demuxers ;; muxers) list=-muxers ;; encoders) list=-encoders ;;
        decoders) list=-decoders ;; filters) list=-filters ;;
    esac
    names_of "$list" | grep -qx -- "$2"
}
need() { # kind name...
    local kind=$1 n missing=
    shift
    for n in "$@"; do have "$kind" "$n" || missing="$missing $n"; done
    if [ -z "$missing" ]; then pass "$kind present: $*"; else fail "$kind missing:$missing"; fi
}
need demuxers concat mpeg matroska vobsub
need muxers matroska ffmetadata
need filters yadif bwdif scale pad setdar color anullsrc
need decoders mpeg2video ac3 dca dvdsub libdav1d
need encoders aac flac libopus ffv1 libsvtav1 libvpx-vp9

# Hardware encoders the bundle was built with (they run only on the matching GPU or driver).
case "$platform" in
    win64) need encoders h264_nvenc hevc_nvenc av1_nvenc hevc_qsv av1_qsv hevc_amf av1_amf ;;
    linux) need encoders h264_nvenc hevc_nvenc av1_nvenc hevc_qsv ;;
    macos) need encoders hevc_videotoolbox ;;
esac

# A software encode through each software encoder: proves the codec libraries are linked in.
for enc in libsvtav1 libvpx-vp9 ffv1; do
    if "$ffmpeg" -v error -hide_banner -f lavfi -i "color=c=black:s=320x240:d=0.2" \
          -frames:v 2 -c:v "$enc" -f null - >/dev/null 2>&1; then
        pass "test encode with $enc"
    else
        fail "test encode with $enc"
    fi
done
for enc in libopus flac aac; do
    if "$ffmpeg" -v error -hide_banner -f lavfi -i "sine=frequency=440:duration=0.2" \
          -c:a "$enc" -f null - >/dev/null 2>&1; then
        pass "test encode with $enc"
    else
        fail "test encode with $enc"
    fi
done

# An AV1 round trip: SVT-AV1 encode, libdav1d decode (the packer verifies its output this way).
if "$ffmpeg" -v error -hide_banner -f lavfi -i "color=c=black:s=320x240:d=0.2" -frames:v 2 \
      -c:v libsvtav1 -f ivf - 2>/dev/null \
   | "$ffmpeg" -v error -hide_banner -c:v libdav1d -i - -f null - >/dev/null 2>&1; then
    pass "AV1 decode with libdav1d (SVT-AV1 round trip)"
else
    fail "AV1 decode with libdav1d (SVT-AV1 round trip)"
fi

check_libraries

if [ "$fails" -eq 0 ]; then echo "PASS: $bin ($platform)"; exit 0; fi
echo "FAILED: $fails check(s) on $bin ($platform)"
exit 1
