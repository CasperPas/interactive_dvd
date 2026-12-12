# InterDVD User Guide

InterDVD turns a DVD into one video file that keeps its menus, and plays such files with working menus.

- **InterDVD Packer** reads a DVD (a `VIDEO_TS` folder or an ISO or Nero NRG image) and writes one `.mkv` file with
  the video, every audio and subtitle track, and the disc's menus.
- **InterDVD Player** plays those files with their menus (buttons, chapters, audio, subtitles, angles),
  and plays any other video file as an ordinary player.

The `.mkv` also plays in VLC, mpv or Plex, without menus, in disc order.

InterDVD does not decrypt discs. Copy-protected discs must be decrypted by other means first.

## Install

| System | Download | How |
|---|---|---|
| Windows 10/11, 64-bit | `InterDVD-<version>-windows-x86_64.zip` | Unzip anywhere and run `dvd-player.exe` or `dvd-packer-gui.exe`. Nothing is installed, and FFmpeg is included. |
| | `InterDVD-<version>-windows-x86_64.msi` | Installs for your user only (no administrator rights) with Start menu entries "InterDVD Player" and "InterDVD Packer", and includes FFmpeg. Remove it in Settings > Apps. |
| macOS 15 or later | `InterDVD-<version>-macos-arm64.dmg` (Apple Silicon) or `InterDVD-<version>-macos-universal.dmg` (Apple Silicon and Intel) | Open the disk image and drag both apps to Applications (or run `Command line/dvd-packer-cli` from the image). The apps are not notarised, so the first start is blocked: try to open the app, then open System Settings > Privacy & Security, scroll to the message about the app and click **Open Anyway** (Apple removed the right-click > Open shortcut in macOS 15). Not verified on **Intel Macs**. |
| Linux x86_64 | `InterDVD-<version>-linux-x86_64.AppImage` | `chmod +x` it and run it (the player); `./InterDVD-...AppImage packer` opens the packer and `... cli --help` the command-line packer. Run only in containers so far (Ubuntu 22.04, Ubuntu 24.04 and Debian 13 under Xvfb, software rendering), not on a physical Linux desktop. The packer, the player and the bundled FFmpeg 9.1 ran there with SVT-AV1. The included FFmpeg has no VAAPI encoder. |

Windows may warn about an unknown publisher (the programs are not code-signed); choose "More info" > "Run
anyway".

Settings (player volume, packer choices) are kept in `%APPDATA%\InterDVD` on Windows and
`~/.config/InterDVD` on macOS and Linux.

## ffmpeg (used for packing)

The packer encodes video with ffmpeg. The packages include FFmpeg 9.1 (LGPL 2.1 or later) beside the
packer, so you do not install anything to pack (the Linux AppImage was run in containers only).
The packer uses, in this order:

1. the ffmpeg you choose: **Choose ffmpeg...** in the packer window, or `--ffmpeg <path>` in `dvd-packer-cli`;
2. the included copy (**Use included ffmpeg** in the window goes back to it);
3. ffmpeg on the `PATH`, and in Homebrew's folders (`/opt/homebrew/bin`, `/usr/local/bin`), so it also finds
   one when the app is started from Finder.

The ffmpeg row of the window shows the version, where it comes from (included, from `PATH`, or chosen by
you) and the video encoders that work on this machine. An encoder that does not work here (no GPU or
driver, or not in the build) is not offered; the list under **Not available here** gives the reason.

The included FFmpeg is built without the GPL parts, so it has **no x264 and no x265**. For those, install a
GPL build of ffmpeg yourself (Windows: `winget install Gyan.FFmpeg`, or a build from
<https://ffmpeg.org/download.html>; macOS: `brew install ffmpeg`; Linux: your distribution's package) and
choose it with **Choose ffmpeg...** or `--ffmpeg`. The player does not need ffmpeg.

Encoders found on the test PC (Windows 11, NVIDIA RTX 3060) with the included FFmpeg: SVT-AV1 (8 and 10 bit),
HEVC NVENC (8 and 10 bit), H.264 NVENC (8 bit), H.264 Media Foundation (8 bit), VP9 and FFV1. AV1 NVENC is
not offered by that GPU. Intel Quick Sync, AMD AMF, VAAPI and VideoToolbox encoders are not verified.

## Packing a disc

1. Open **InterDVD Packer**. Click **Open VIDEO_TS folder...** or **Open disc image...**, or drop the folder
   or image on the window.
2. Pick a preset on **Summary / Presets**:
   - **Archival AV1 10-bit** (SVT-AV1): small files, slow.
   - **Fast HEVC Hardware** (the first working NVIDIA, Intel, AMD or, on a Mac, VideoToolbox HEVC encoder): fast, larger files.
   - **Balanced Upscale** (SVT-AV1, 10-bit, CRF 24): deinterlaced and scaled to 1080 lines.
3. Optional: **Video** (encoder, quality, speed, 10-bit, deinterlacing, upscale; see Advanced below),
   **Audio and Subtitles** (leave tracks out, change an audio track's codec), **Structure** (skip titles or
   menus, change what plays first).
4. Click **Save as...** to choose the output file, then **Start pack**. Progress shows per stage. You can
   cancel; starting again later resumes from the finished parts (the work folder next to the output,
   `<name>.work`, which a successful pack removes). A work folder belongs to one disc: if it was made for
   another disc (or by an older version), packing stops and asks you to remove that folder or save the `.mkv` under another name.
   Resume uses the ffmpeg you chose in the window when the unfinished pack did not record one; if that ffmpeg
   lacks the encoder, the window says so and asks you to choose another.

**Video > Advanced** is closed until you open it. It holds the encoder's own options (for example
constant quality or an average bitrate with a peak rate, the keyframe interval, and for SVT-AV1 the tuning,
film grain and sharpness), the **Extra options** box (one `name=value` per line, for an ffmpeg option the
encoder lists) and **Reset to defaults**. **Test settings** encodes one second with the current settings,
as Start will, and reports whether they work; choosing another ffmpeg clears that result. A value the encoder
refuses is shown in the window, and the pack does not start until it is fixed. The Extra options box refuses
options that could move keyframes, read or write files, or set rate control, quality, size, colour or bit depth,
and a dictionary option takes only the picture and speed keys InterDVD allows for that encoder
(`crates/dvd-transcode/src/encoder_param_allow_list.rs`).

Command line: `dvd-packer-cli pack <disc> -o out.mkv --preset fast-hevc-hardware` (`--help` lists every
option; the work folder is `out.work` next to the output unless `--work <folder>` is given, and
a folder given that way is kept after the pack;
`inspect <disc>` prints the disc's structure).

Encoders and advanced options on the command line:

- `dvd-packer-cli pack --list-encoders` lists every encoder with its test result here (8-bit, 10-bit, or why it
  is not usable); `pack --list-presets` lists the presets this ffmpeg can use.
- `pack --video-codec <name>` takes a name from that list, e.g. `svt-av1` or `hevc-nvenc`.
- `pack --list-encoder-options <codec>` (or `all`) lists an encoder's advanced options, with their IDs and ranges.
- `pack ... --encoder-option ID=VALUE` sets one (repeatable). `--encoder-option ffmpeg:NAME=VALUE` passes an
  ffmpeg option the encoder lists, within the same limits as the Extra options box. A bad ID or value stops the
  command before the pack starts.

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

- Encrypted (CSS) discs are not supported; UDF-only images without an ISO 9660 part (also inside an
  NRG image) fail with an error, as do track-at-once (TAO) NRG images; disc-at-once (DAO) NRG
  images are read like ISO images.
- Switching angles in the middle of a scene jumps briefly (it is a seek).
- The on-screen controls cover the bottom of the picture while they are shown, and subtitles there with them.
- Menus whose cells are far apart in the file cost a short seek between them.
- Disc menus with background audio, multi-angle discs and discs with different audio sets per title set
  were not available for testing; they may misbehave.
- The Linux package has run only in containers, not on a physical Linux desktop; FUSE mounting and hardware
  decoding are untested. The macOS package was tried on
  one Apple Silicon Mac only (see Install). The borderless window's dragging, resizing and snapping have
  been checked by script only; if they misbehave, start with `--native-frame`.
- Encoders not tried: Intel Quick Sync, AMD AMF, VAAPI and H.264 VideoToolbox; AV1 NVENC needs
  a GPU with an AV1 encoder. A hardware encoder that fails its test is not offered; see the ffmpeg section.
- Advanced options are checked against each encoder's option table (names, ranges, allowed values).
  **Test settings** runs a one-second encode with the chosen settings to check them with the encoder itself.
- No automatic updates and no network access: download new versions by hand.

## Licences

InterDVD is licensed under the Apache License 2.0 (`LICENSE`, `NOTICE`). The Rust components it is built
from are listed with their licences in `THIRD-PARTY-NOTICES.html`. The player uses libmpv, shipped as a
separate LGPL library you may replace; see the libmpv licence folder in the package (`SOURCE.txt` says
where its source is and how to replace it). The Windows packages include FFmpeg 9.1 as a separate program under
the LGPL 2.1 or later: its licence texts and the source notes are in `licenses/ffmpeg/`, and it can be
replaced by another ffmpeg. `ffmpeg -buildconf` (in the `ffmpeg` folder) prints how it was built.
