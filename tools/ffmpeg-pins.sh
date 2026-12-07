# Pinned versions, source archives and SHA-256 hashes for tools/make-lgpl-ffmpeg.sh.
# Sourced, not executed. Every archive is verified before it is unpacked; a changed
# pin needs a new hash computed from a download made for that pin.
#
# Licences (checked from each archive's own licence file):
#   FFmpeg 9.1            LGPL-2.1-or-later (COPYING.LGPLv2.1; no --enable-gpl, --enable-nonfree, --enable-version3)
#   SVT-AV1 v4.3.0        BSD-3-Clause-Clear (LICENSE.md) with the AOM patent licence (PATENTS.md)
#   libvpx v1.17.0        BSD-3-Clause (LICENSE), with PATENTS
#   libopus 1.6.1         BSD-3-Clause (COPYING)
#   nv-codec-headers      MIT (notices in the headers; the n13.1.15.0 archive has no separate LICENSE file)
#   AMF v1.5.3 headers    MIT (LICENSE.txt)
#   libvpl v2.17.0       MIT (LICENSE); successor of oneVPL, maintained by Intel (intel/libvpl)
#   dav1d v1.5.5         BSD-2-Clause (COPYING)
#
# FFmpeg release signature: signed by "FFmpeg release signing key <ffmpeg-devel@ffmpeg.org>",
# primary key fingerprint FCF986EA15E6E293A5644F10B4322F04D67658D8 (as published on
# https://ffmpeg.org/download.html). The tarball's .asc checks out against it. Post-quantum
# .pq.asc is fetched and hashed but not verified by the scripts (needs sq).

FFMPEG_VERSION=9.1
FFMPEG_URL=https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz
FFMPEG_SHA256=1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
FFMPEG_ASC_URL=https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz.asc
FFMPEG_ASC_SHA256=8c0bf6017492434e11766c6cc841b30e4a6b31e896eaf813de0acd05757fd50e
FFMPEG_PQ_ASC_URL=https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz.pq.asc
FFMPEG_PQ_ASC_SHA256=0929980a0a39e43165a8f64dd2c7944f9bdb8f0c358647b3a159d7d7c8ab7b18
FFMPEG_KEY_URL=https://ffmpeg.org/ffmpeg-devel.asc
FFMPEG_KEY_SHA256=397b3becedcd5a98769967ff1ff8501ddc89f8368b8f766e4701377d7dbaabe5
FFMPEG_SIGNING_KEY=FCF986EA15E6E293A5644F10B4322F04D67658D8

SVT_AV1_VERSION=4.3.0
SVT_AV1_URL=https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/v4.3.0/SVT-AV1-v4.3.0.tar.gz
SVT_AV1_SHA256=95ce8fc2381ba707e65ac8b9b2e165915bfbe9cd4d2f7b0f58d64ce31bd98f6d

LIBVPX_VERSION=1.17.0
LIBVPX_URL=https://github.com/webmproject/libvpx/archive/refs/tags/v1.17.0.tar.gz
LIBVPX_SHA256=1020f184046187baa2985dbde38e0691f49c44088bca7a1842b0236c6081dc0a

OPUS_VERSION=1.6.1
OPUS_URL=https://downloads.xiph.org/releases/opus/opus-1.6.1.tar.gz
OPUS_SHA256=6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1

NV_CODEC_HEADERS_VERSION=13.1.15.0
NV_CODEC_HEADERS_URL=https://github.com/FFmpeg/nv-codec-headers/archive/refs/tags/n13.1.15.0.tar.gz
NV_CODEC_HEADERS_SHA256=2255bc74d038b95aa4be30f5f66322c2176acbdb90ada1851db6993536fbeaf7

AMF_VERSION=1.5.3
AMF_URL=https://github.com/GPUOpen-LibrariesAndSDKs/AMF/archive/refs/tags/v1.5.3.tar.gz
AMF_SHA256=eb7d7d14c239117478f229cf174dc359fa2ba1e0817a7cb16277cc5251709f0f

# dav1d: software AV1 decoder (FFmpeg's native av1 decoder is hardware-only). Source from the
# VideoLAN project's GitHub mirror (github.com/videolan/dav1d), tag 1.5.5.
DAV1D_VERSION=1.5.5
DAV1D_URL=https://github.com/videolan/dav1d/archive/refs/tags/1.5.5.tar.gz
DAV1D_SHA256=76ad07ab121d68407b64a6f50f540c90ca0b066d178bdc9adbea14acf4ce25a9

# libvpl (intel/libvpl, the maintained successor of oneVPL). FFmpeg 9.1 needs pkg-config "vpl >= 2.6".
LIBVPL_VERSION=2.17.0
LIBVPL_URL=https://github.com/intel/libvpl/archive/refs/tags/v2.17.0.tar.gz
LIBVPL_SHA256=4de3e2faf1e8307fb282e4a43f443191810f6a6b0a484fffa7995ba1c814c6ec

# Build image: Debian trixie, pinned by manifest digest; apt reads a dated snapshot.
DEBIAN_IMAGE_DIGEST=sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
DEBIAN_SNAPSHOT=20261201T000000Z

# Linux x86_64 bundle: Ubuntu 22.04 (glibc 2.35), so the bundle runs where the AppImage does. Image
# pinned by digest; apt reads the Ubuntu snapshot of the same date (tools/ffmpeg-linux.Dockerfile).
UBUNTU_IMAGE_DIGEST=sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb
UBUNTU_SNAPSHOT=20261201T000000Z
