#!/usr/bin/env bash
# Builds the dev-only libdvdnav trace oracle into tools/oracle/build/.
# Run from an MSYS2 UCRT64 shell (see README.md for prerequisites).
#
# The oracle reads libdvdnav's private state, so it compiles against the
# internal headers of the exact libdvdnav release that is installed. The
# matching source release is downloaded once into vendor/ (git-ignored)
# and verified by its SHA-256.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
version=7.0.0
sha256=a2a18f5ad36d133c74bf9106b6445806fa253b09141a46392550394b647b221e
tarball="libdvdnav-$version.tar.xz"
url="https://download.videolan.org/pub/videolan/libdvdnav/$version/$tarball"

for pkg in dvdnav dvdread; do
  pkg-config --exists "$pkg" || { echo "missing pkg-config package: $pkg" >&2; exit 1; }
done
installed="$(pkg-config --modversion dvdnav)"
if [ "$installed" != "$version" ]; then
  echo "libdvdnav $installed is installed; this oracle is pinned to $version" >&2
  exit 1
fi

mkdir -p "$here/vendor" "$here/build"
if [ ! -f "$here/vendor/libdvdnav-$version/src/dvdnav_internal.h" ]; then
  curl -fsSL -o "$here/vendor/$tarball" "$url"
  echo "$sha256  $here/vendor/$tarball" | sha256sum -c -
  tar -xJf "$here/vendor/$tarball" -C "$here/vendor"
fi

# -idirafter: the vendored tree only supplies the private headers; public
# headers come from the installed packages.
gcc -std=c11 -O2 -Wall -Wextra -Wno-unused-parameter \
  $(pkg-config --cflags dvdnav dvdread) \
  -idirafter "$here/vendor/libdvdnav-$version/src" \
  "$here"/src/*.c \
  $(pkg-config --libs dvdnav dvdread) \
  -o "$here/build/dvd-trace-oracle"
echo "built $here/build/dvd-trace-oracle"
