InterDVD for Windows (64-bit)
=============================

InterDVD packs a DVD (VIDEO_TS folder or ISO/NRG image) into one Matroska file
that keeps its menus, and plays such files with working menus.

Programs in this folder
-----------------------
- dvd-player.exe      InterDVD Player: plays packed DVD files with their menus,
                      and any other video file plainly. Drop a file on the
                      window or use Open.
- dvd-packer-gui.exe  InterDVD Packer: choose a disc, a preset and an output
                      file, then Start pack.
- dvd-packer-cli.exe  The packer for the command line (dvd-packer-cli --help).
- libmpv-2.dll        The video library the player uses (LGPL; see
                      licenses/libmpv/SOURCE.txt). It can be replaced by
                      another libmpv-2.dll.
- ffmpeg\             FFmpeg 9.1 (LGPL 2.1 or later): ffmpeg.exe and ffprobe.exe
                      for the packer, with the libraries they load. It can be
                      replaced (see licenses/ffmpeg/SOURCE.txt).

ffmpeg
------
The packer uses the ffmpeg in the ffmpeg folder unless you choose another one, and
ffmpeg on PATH only when neither is there. To use another ffmpeg, choose it in the
packer window ("Choose ffmpeg...") or pass --ffmpeg to dvd-packer-cli. "Use included
ffmpeg" goes back to this one.

The included FFmpeg has no x264 or x265 (they are GPL). For those, install a GPL
ffmpeg build and choose it as above. The packer lists the encoders that work on
this PC; dvd-packer-cli pack --list-encoders says why the others are missing.

Nothing is installed: unzip anywhere and run. Settings are kept in
%APPDATA%\InterDVD (player volume, packer choices).

Full guide: docs/user-guide.md in the InterDVD repository.

Licences
--------
InterDVD: Apache License 2.0 (LICENSE, NOTICE).
Rust crates it is built from: THIRD-PARTY-NOTICES.html.
libmpv: GNU LGPL, see licenses/libmpv/.
FFmpeg: GNU LGPL 2.1 or later, and the licences of the codec libraries
        it contains, see licenses/ffmpeg/ (SOURCE.txt lists the sources).
