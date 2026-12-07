# Build image for tools/make-lgpl-ffmpeg.sh: the win64 cross compiler (mingw-w64) and the
# native Linux toolchain, in one pinned image. The base is pinned by digest and apt reads a
# dated Debian snapshot, so a rebuild gets the same toolchain packages.
# Pins: tools/ffmpeg-pins.sh (DEBIAN_IMAGE_DIGEST, DEBIAN_SNAPSHOT); the script passes them in.
#
# Build: docker build --build-arg DEBIAN_IMAGE_DIGEST=... --build-arg DEBIAN_SNAPSHOT=... \
#          -f tools/ffmpeg-win64.Dockerfile -t idvd-ffmpeg-builder <context>

ARG DEBIAN_IMAGE_DIGEST
FROM debian@${DEBIAN_IMAGE_DIGEST}

ARG DEBIAN_SNAPSHOT
RUN rm -f /etc/apt/sources.list.d/debian.sources \
 && printf 'deb [check-valid-until=no] http://snapshot.debian.org/archive/debian/%s trixie main\n' "$DEBIAN_SNAPSHOT" \
      > /etc/apt/sources.list \
 && printf 'Acquire::Check-Valid-Until "false";\nAcquire::Retries "3";\n' > /etc/apt/apt.conf.d/99snapshot

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      build-essential pkg-config nasm yasm cmake ninja-build meson python3 \
      curl ca-certificates xz-utils perl file binutils \
      gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64 \
      libva-dev libdrm-dev \
 && rm -rf /var/lib/apt/lists/*

# Non-root build user is not needed: the container is discarded after each run.
WORKDIR /work
