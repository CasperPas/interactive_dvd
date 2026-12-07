#!/usr/bin/env bash
# Checks the build-stamp key of tools/make-lgpl-ffmpeg.sh without building anything (no Docker,
# no compiler): the key is the same for unchanged inputs, changes when a pin, the script or the
# builder Dockerfile changes, and the stamp names differ with the key. Runs on bash 3.2 and on the
# BSD userland of macOS as well as on Linux and Git Bash.
#
# Usage: tools/test-make-lgpl-ffmpeg-stamps.sh

set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
IDVD_FFMPEG_TEST_NO_MAIN=1
export IDVD_FFMPEG_TEST_NO_MAIN
. "$HERE/make-lgpl-ffmpeg.sh"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir "$WORK/tools"
cp "$HERE/ffmpeg-pins.sh" "$HERE/make-lgpl-ffmpeg.sh" "$HERE/ffmpeg-win64.Dockerfile" "$HERE/ffmpeg-linux.Dockerfile" "$WORK/tools/"

failures=0
check() { # description, condition result (0 = holds)
    if [ "$2" -eq 0 ]; then
        echo "ok: $1"
    else
        echo "FAIL: $1" >&2
        failures=$((failures + 1))
    fi
}
same() { [ "$1" = "$2" ] && echo 0 || echo 1; }
differs() { [ "$1" != "$2" ] && echo 0 || echo 1; }

base=$(build_key "$WORK/tools")
check "key is 16 hex characters" "$(printf '%s' "$base" | grep -Eq '^[0-9a-f]{16}$'; echo $?)"
check "unchanged inputs give the same key (reuse)" "$(same "$base" "$(build_key "$WORK/tools")")"

echo "# a pin changed" >> "$WORK/tools/ffmpeg-pins.sh"
check "a changed pin changes the key (rebuild)" "$(differs "$base" "$(build_key "$WORK/tools")")"
cp "$HERE/ffmpeg-pins.sh" "$WORK/tools/ffmpeg-pins.sh"
check "restoring the pin restores the key (reuse of the first build)" "$(same "$base" "$(build_key "$WORK/tools")")"

echo "# a configure flag changed" >> "$WORK/tools/make-lgpl-ffmpeg.sh"
check "a changed script changes the key (rebuild)" "$(differs "$base" "$(build_key "$WORK/tools")")"
cp "$HERE/make-lgpl-ffmpeg.sh" "$WORK/tools/make-lgpl-ffmpeg.sh"

echo "# a package changed" >> "$WORK/tools/ffmpeg-win64.Dockerfile"
check "a changed builder image changes the key (rebuild)" "$(differs "$base" "$(build_key "$WORK/tools")")"
cp "$HERE/ffmpeg-win64.Dockerfile" "$WORK/tools/ffmpeg-win64.Dockerfile"

echo "# a Linux image changed" >> "$WORK/tools/ffmpeg-linux.Dockerfile"
check "a changed Linux builder image changes the key (rebuild)" "$(differs "$base" "$(build_key "$WORK/tools")")"
cp "$HERE/ffmpeg-linux.Dockerfile" "$WORK/tools/ffmpeg-linux.Dockerfile"

other=$(stamp_path "$WORK/deps" "$base" ffmpeg)
changed=$(stamp_path "$WORK/deps" "0123456789abcdef" ffmpeg)
check "stamp names follow the key" "$(differs "$other" "$changed")"
check "a stamp is named for its step" "$(differs "$other" "$(stamp_path "$WORK/deps" "$base" opus)")"

if [ "$failures" -ne 0 ]; then
    echo "$failures check(s) failed" >&2
    exit 1
fi
echo "PASS: build stamps"
