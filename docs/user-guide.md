# InterDVD User Guide

InterDVD turns a DVD into one video file that keeps its menus, and plays such files with working menus.

- **InterDVD Packer** reads a DVD (a `VIDEO_TS` folder or an ISO image) and writes one `.mkv` file with
  the video, every audio and subtitle track, and the disc's menus.
- **InterDVD Player** plays those files with their menus (buttons, chapters, audio, subtitles, angles),
  and plays any other video file as an ordinary player.

The `.mkv` also plays in VLC, mpv or Plex, without menus, in disc order.

InterDVD does not decrypt discs. Copy-protected discs must be decrypted by other means first.

## Install

| System | Download | How |
|---|---|---|
| Windows 10/11, 64-bit | `InterDVD-<version>-windows-x86_64.zip` | Unzip anywhere and run `dvd-player.exe` or `dvd-packer-gui.exe`. Nothing is installed. |
| | `InterDVD-<version>-windows-x86_64.msi` | Installs for your user only (no administrator rights) with Start menu entries "InterDVD Player" and "InterDVD Packer". Remove it in Settings > Apps. |
| macOS 27 or later, Apple Silicon | `InterDVD-<version>-macos-arm64.dmg` | Open the disk image and drag both apps to Applications (or run `Command line/dvd-packer-cli` from the image). The apps are not notarised, so the first start is blocked: try to open the app, then open System Settings > Privacy & Security, scroll to the message about the app and click **Open Anyway** (Apple removed the right-click > Open shortcut in macOS 15). **Intel Macs:** not verified. |
| Linux x86_64 | `InterDVD-<version>-linux-x86_64.AppImage` | `chmod +x` it and run it (the player); `./InterDVD-...AppImage packer` opens the packer and `... cli --help` the command-line packer. Run only in containers (Debian 13, Ubuntu 22.04 and 24.04; software rendering), not on a physical Linux desktop. |

Windows may warn about an unknown publisher (the programs are not code-signed); choose "More info" > "Run
anyway".

Settings (player volume, packer choices) are kept in `%APPDATA%\InterDVD` on Windows and
`~/.config/InterDVD` on macOS and Linux.

## ffmpeg (needed for packing)

The packer uses ffmpeg to encode video. It is not included; install it once:

- Windows: `winget install Gyan.FFmpeg`, or download a build from <https://ffmpeg.org/download.html>.
- macOS: `brew install ffmpeg`.
- Linux: your distribution's `ffmpeg` package.

The packer looks for ffmpeg on the `PATH` and in Homebrew's folders (`/opt/homebrew/bin`, `/usr/local/bin`), so it also finds it when the app is started from Finder. If it is somewhere else, click **Choose ffmpeg...** in the
packer window (or pass `--ffmpeg <path>` to `dvd-packer-cli`). The window shows which ffmpeg it found and
which video encoders it offers; presets that need an encoder your ffmpeg lacks are marked. The player does
not need ffmpeg.

## Packing a disc

1. Open **InterDVD Packer**. Click **Open VIDEO_TS folder...** or **Open ISO image...**, or drop the folder
   or image on the window.
2. Pick a preset on **Summary / Presets**:
   - **Archival AV1 10-bit** (SVT-AV1): small files, slow.
   - **Fast HEVC Hardware** (NVIDIA/Intel/AMD encoder): fast, larger files.
   - **Balanced Upscale** (x265): scaled to 1080 lines.
3. Optional: **Video** (codec, quality, deinterlacing), **Audio and Subtitles** (leave tracks out, change
   an audio track's codec), **Structure** (skip titles or menus, change what plays first).
4. Click **Save as...** to choose the output file, then **Start pack**. Progress shows per stage. You can
   cancel; starting again later resumes from the finished parts (the work folder next to the output,
   `<name>.work`). A work folder belongs to one disc: if it was made for another disc (or by an older
   version), packing stops and asks you to remove that folder or save the `.mkv` under another name.

Command line: `dvd-packer-cli pack <disc> -o out.mkv --preset fast-hevc-hardware` (`--help` lists every
option; the work folder is `out.work` next to the output unless `--work <folder>` is given;
`inspect <disc>` prints the disc's structure).

## Playing

Open **InterDVD Player** and drop a file on the window, or click **Open a file**. Packed DVD files start
like the disc (warning screens, then the menu); other files play straight away. If a packed file's menu
data is damaged, the player says so and plays it without menus.

The controls float over the bottom of the video and hide after 2.5 seconds without mouse or key input;
move the mouse to bring them back. The title bar at the top hides with them: drag it to move the window,
double-click it to maximise. Drag a window edge to resize.

| Control | What it does |
|---|---|
| Root Menu / Title Menu | The disc's main menu / title menu (packed DVD files only) |
| Audio / Subtitles / Angle | Choose a soundtrack, subtitles (or Off), a camera angle (angles: DVD files only) |
| Previous / Play-Pause / Next | Previous chapter, pause, next chapter |
| Speaker and slider | Mute and volume (remembered for next time) |
| Seek bar | Click or drag to jump; the bubble shows the time and chapter. Gaps mark chapter starts. |
| Square icon | Fullscreen |

In a menu, point at a button and click it, or use the arrow keys and Enter.

| Key | Action |
|---|---|
| Space | Pause / play |
| Arrows | Move between menu buttons; during playback left/right jump 5 s, up/down 60 s |
| Enter | Press the selected menu button |
| 1-9 | Select menu button 1-9 |
| M / T | Root menu / title menu |
| Backspace | Resume playback after a menu |
| N or Page Down / P or Page Up | Next / previous chapter |
| A / S / G | Next audio / subtitle / angle |
| F | Fullscreen |
| H | Hide or show the controls |
| O | Open a file |
| Q | Quit |

Mouse wheel or trackpad: scroll up/down for volume; scroll sideways (or hold Shift) to move 5 seconds
per step. Moving through the video this way is blocked while a disc menu is showing, as on a DVD player.

Subtitles for an ordinary video: drop a `.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`/`.idx` or `.sup` file on
the window; it appears in the Subtitles menu.

Player options (`dvd-player --help`): `--native-frame` uses the system window frame instead of the
borderless one (use it if dragging or resizing misbehaves); `--backdrop auto|blur|flat` chooses the
background of the controls (blurred video, or a plain translucent fill; `auto` switches to plain on slow
graphics, and keeps the blur on macOS); `--mute` starts muted this time only.

## Known limits

- Encrypted (CSS) discs are not supported; UDF-only images without an ISO 9660 part fail with an error.
- Switching angles in the middle of a scene jumps briefly (it is a seek).
- The on-screen controls cover the bottom of the picture while they are shown, and subtitles there with them.
- Menus whose cells are far apart in the file cost a short seek between them.
- Disc menus with background audio, multi-angle discs and discs with different audio sets per title set
  were not available for testing; they may misbehave.
- The Linux package has run only in containers, not on a physical Linux desktop; FUSE mounting and hardware
  decoding are untested. The macOS package was tried on one Apple Silicon Mac only (see Install). The borderless window's dragging, resizing and snapping have been checked by script only;
  if they misbehave, start with `--native-frame`.
- No automatic updates and no network access: download new versions by hand.

## Licences

InterDVD is licensed under the Apache License 2.0 (`LICENSE`, `NOTICE`). The Rust components it is built
from are listed with their licences in `THIRD-PARTY-NOTICES.html`. The player uses libmpv, shipped as a
separate LGPL library you may replace; see the libmpv licence folder in the package (`SOURCE.txt` says
where its source is and how to replace it). ffmpeg is installed separately and keeps its own licence.
