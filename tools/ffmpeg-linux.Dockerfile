# Image for the Linux x86_64 FFmpeg bundle of tools/make-lgpl-ffmpeg.sh native. The base is
# Ubuntu 22.04 (glibc 2.35, libstdc++ 3.4.30): the bundle must load on every system the AppImage
# supports, so nothing in it may need a newer C library than that. Pinned by manifest digest; apt
# reads a dated Ubuntu snapshot, so a rebuild gets the same toolchain packages.
# Pins: tools/ffmpeg-pins.sh (UBUNTU_IMAGE_DIGEST, UBUNTU_SNAPSHOT); the script passes them in.
#
# Image build: docker build --build-arg UBUNTU_IMAGE_DIGEST=... --build-arg UBUNTU_SNAPSHOT=... \
#                -f tools/ffmpeg-linux.Dockerfile -t idvd-ffmpeg-builder-linux <context>

ARG UBUNTU_IMAGE_DIGEST
FROM ubuntu@${UBUNTU_IMAGE_DIGEST}

# The base image has no CA certificates, and the snapshot server redirects to HTTPS: they come first,
# from the image's own archive.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*

ARG UBUNTU_SNAPSHOT
RUN for suite in jammy jammy-updates jammy-security; do \
      printf 'deb [check-valid-until=no] https://snapshot.ubuntu.com/ubuntu/%s %s main universe\n' "$UBUNTU_SNAPSHOT" "$suite"; \
    done > /etc/apt/sources.list \
 && rm -f /etc/apt/sources.list.d/* \
 && printf 'Acquire::Check-Valid-Until "false";\nAcquire::Retries "3";\n' > /etc/apt/apt.conf.d/99snapshot

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      build-essential pkg-config nasm yasm cmake ninja-build python3 python3-pip \
      curl ca-certificates xz-utils perl file binutils \
 && rm -rf /var/lib/apt/lists/*

# Meson 1.7.2: dav1d needs a newer meson than Ubuntu 22.04 ships (0.61).
RUN python3 -m pip install --no-cache-dir meson==1.7.2

WORKDIR /work
