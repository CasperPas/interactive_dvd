# Backlog

Open issues that do not block the phase they were found in.

## Phase 1: hidden processes and bundled lookup

- **`extract --probe` Ctrl-C not seen on a live ffprobe.** The Ctrl-C ended the run with `Error: cancelled`, but in the sample the probe child had already exited when the process list was read. The kill path is the same `run_capture` used by the other stages (verified there), so this is a test-coverage gap. Re-test on a disc whose segments take longer to probe.
- **Ctrl-C not delivered when the CLI is started from a background Git Bash task.** In that setup the CLI ignored a real CTRL_C_EVENT (its handler never ran) and finished the pack. The same CLI started from PowerShell took the cancel path. Cause not confirmed (most likely an inherited ignore flag from the Bash session). Check a foreground Git Bash session and a plain Windows Terminal session before release.
- **Console window watcher checked on Windows Terminal only.** Here the default console host is Windows Terminal, which shows each console as a tab (the watcher reads the tab title). A machine with the classic console host (`ConsoleWindowClass` windows) has not been run.
- **Watcher run without a bundled copy not done.** The release GUI was checked with the bundled ffmpeg (`ffmpeg/` beside the exe). The PATH-only path uses the same `tool_command`, but it has no watcher run.
- **Encoder test encodes are not cancel-aware.** `FfmpegTools::encoder_usable` runs a 0.2 s test encode for hardware encoders and reaps it with `status()`. It is not stopped by the cancel token. Acceptable while it stays that short.
- **Bundled lookup on macOS and Linux is unit-tested only** (candidate folders). Not run on either platform; the phase 3 packages will exercise it.
- **Killing the CLI or GUI from outside still orphans ffmpeg** (existing item, unchanged in this phase).
- **Baseline build location.** The baseline binaries and the resume work folder were put in `C:/Users/Caspe/Projects/idvd-build-baseline/baseline-0.1.0/` instead of `target/baseline-0.1.0/`, because a Bash hook blocks commands that mention `target`. Move them if the user prefers (the work folder is needed by phase 6).

## Phase 2: LGPL FFmpeg build

- **macOS not built.** `tools/make-lgpl-ffmpeg.sh native` on macOS is desk-checked only (BSD tools, bash 3.2, `-lc++`, `@loader_path` rpath, `MACOSX_DEPLOYMENT_TARGET` default 11.0, VideoToolbox). The user builds it on an Apple Silicon Mac. Prerequisites: `brew install cmake ninja nasm pkg-config gnupg`, Xcode command line tools. Command: `IDVD_FFMPEG_DOWNLOADS=<dir> bash tools/make-lgpl-ffmpeg.sh native <PREFIX>`. Check: `bash tools/check-lgpl-ffmpeg.sh --platform macos <PREFIX>/bin`, last line `PASS`.
- **Pack and `locate` not re-run on the clean bundle.** Both NEF packs (SVT-AV1 and HEVC NVENC) passed on the earlier win64 bundle, with `--ffmpeg` given. `FfmpegTools::locate` was not exercised, and the packs were not repeated after the clean rebuild.
- **Linux bundle is a tar on this Windows host** (symlinks). The host check was not run on it; the in-container check passed. Not run on a physical Linux machine.
- **Source archive size.** The AMF headers tarball (about 624 MB) is inside `ffmpeg-sources-9.1.tar.xz` because the pins include it whole. Consider a smaller extract of the header directory.
- **`pq.asc` not verified by the script.** The FFmpeg signature check needs `sq` (not run here); the pinned fingerprint is FCF986EA15E6E293A5644F10B4322F04D67658D8.
- **dav1d comes from a GitHub mirror.** VideoLAN GitLab returned a bot challenge to the fetch tool; the tarball hash was taken from the downloaded archive.
- **Windows host has no `objdump`.** The win64 DLL-import check step fails on this host without it; the check script should treat a missing `objdump` as a skip with a warning, or the host run must use `--skip-library-check`.
- **Licences are copied into the bundle here, but packaging into the app is phase 3.**

## Phase 4: encoder detection

- **Open question: old work folders with fixed AMF or QSV segments.** The encode fingerprint covers the settings, not the ffmpeg arguments. An unfinished pack made by the previous version with `av1-amf`, `hevc-amf`, `av1-qsv` or `hevc-qsv` resumes its already encoded segments without the fixed options (`-forced_idr 1` for AMF, `nv12` for 8-bit QSV). Adding the arguments to the fingerprint would re-encode those packs; keeping the fingerprint keeps them resumable. Decide before release (the default SVT-AV1 fingerprint is unchanged either way).
- **Encoders not verified on hardware here** (argument tests and the probe only): QSV (AV1, HEVC, H.264, VP9: "Error creating a MFX session"), AMF (AV1, HEVC, H.264), VAAPI (all, the device is Linux-only), AV1 NVENC ("No capable devices found" on the RTX 3060), AV1 Media Foundation, H.264 Media Foundation 10-bit (not offered by the table). HEVC Media Foundation is listed but fails on this GPU for any input (`E_FAIL` on frame submit), so it is refused. VideoToolbox H.264 and HEVC are macOS only.
- **Software fallback changed to SVT-AV1 for every hardware encoder** (the phase text asks for it; only SVT-AV1 is bundled). For HEVC and H.264 this suggests an AV1 output. The message says "use the software encoder svt-av1 instead".
- **Balanced Upscale is now SVT-AV1 10-bit CRF 24** (was x265 10-bit CRF 20). User docs still say x265: `README.md` (presets table, `--video-codec` list) and `docs/user-guide.md`. Those files are outside this phase's ownership; update them in phase 6.
- **Start and the CLI probe the chosen encoder again** (the GUI's detection probes all encoders once; the pack job probes its encoder before it starts). Costs about one probe at Start; not shared between the two.
- **Worst-case detection time** is four probes at a time with a 10 s limit each, two bit depths per encoder: 120 s if every listed encoder hangs. Measured here: 5.4 to 5.8 s with 24 encoders, 8 listed.
- **Bundled ffmpeg not used for this check.** Verification used `C:/Apps/ffmpeg/bin` (2024-10-10 full GPL build, listed by the window as "from PATH"). The LGPL bundle from phase 2 has no x265/x264 and a different encoder list; run `--list-encoders` on it before release.
- **Window freeze not measured under interaction.** Detection runs on a worker thread. The automation script's screenshot came 1.6 s after ready. The Encoder dropdown's Hardware/Software headings were not seen open (the script cannot click a combo box); only the collapsed "Not available here (16)" list is in the screenshot.
- **Resume with an encoder that is not usable** shows the "started with the encoder X from <ffmpeg>" message (`app.rs`). Not exercised in the window.
- **Cross-platform.** `dvd-transcode` passes `cargo check` and `clippy -D warnings` for `x86_64-unknown-linux-gnu`. The packer CLI and GUI do not cross-check from Windows (their `build.rs` icon step is Windows-only). macOS is not compiled.
- **Probe output files** go to the system temp folder as `idvd-probe-<pid>-<codec>-<bits>.mkv` and are deleted when the probe ends; a killed process can leave one behind.
- **Public API changes:** `TranscodeError::TimedOut` (new variant), `FfmpegTools` gained `probes`, `encoder_usable` and `ten_bit_usable` take a `VideoCodec`, `encoder_probe`, `probe_encoders`, `encoder_problem`, `Preset::candidate_codecs`, `ffmpeg_process::run_capture_limited`, `ffmpeg_command::keyframe_argument`, `video_filter`. Out-of-tree callers of `encoder_usable(&str)` must change.
- **Resolved by this phase:** the phase 1 item "Encoder test encodes are not cancel-aware". The probe runs through the cancel-aware, time-limited runner.

## Phase 5: advanced encoder options

- **Not verified on hardware:** AMF, QSV, VAAPI, Media Foundation and VideoToolbox option names and bitrate targets (no such device here; names come from the phase table and the encoder help only). AV1 NVENC options are checked against ffmpeg's listing; a run needs an AV1-capable GPU.
- **SVT-AV1 tune labels** (0 visual quality, 1 PSNR, 2 SSIM) follow ffmpeg's option help. The visual result of each tune is not compared.
- **AMF adaptive quantisation** is not offered (the AMF option set is not implemented).
- **Quality range in the window.** The Quality slider clamps to the encoder's table range (SVT-AV1 18 to 32). The CLI takes `--quality 35` for SVT-AV1 unchanged, so a value above 32 set in the CLI shows as 32 in the window. Decide whether the window range should follow the CLI.
- **Window and CLI settings files.** The GUI test run saved its settings on quit (ffmpeg path and SVT-AV1 options in the user's settings file). Reset them in the window if the test values are unwanted.
- **Development script steps** `ffmpeg <path>` and `window-size <w> <h>` are for screenshots and checks only.
- **macOS not compiled.** `x86_64-unknown-linux-gnu` passes `cargo check` for the whole workspace. No macOS target is installed here.

## Phase 3: packages and licences

- **Source archive replaced.** `ffmpeg-sources-9.1.tar.xz` now holds the AMF headers (`amf-include/`, listed in SHA256SUMS) instead of the 624 MB AMF tarball: 54.8 MB, SHA-256 `daf7d027651ea18a4f560c40bdae88ce96d5da6d794a30bdf695cca813a6d617`. This resolves the phase 2 item "Source archive size". The phase 2 record (SHA-256 `9fd3d2ee...`) is superseded. The archive's SHA256SUMS verified after extraction; a build from it still fetches the AMF tarball and checks its pinned hash.
- **Mingw runtime notices fetched upstream.** The GCC Runtime Library Exception (gcc-14.2.0 tag) and the winpthreads licence (mingw-w64 v12.0.0) are in `packaging/licenses/windows-runtime/`, with SHA-256 in `packaging/FFMPEG-SOURCE.txt`. Not taken from the builder image. Recheck them when the builder image changes its GCC.
- **Windows bundle DLL import check skipped here.** No `objdump` on this PC, so `check-lgpl-ffmpeg.sh` prints a skip line for the win64 import check. The imports were checked in the builder image (phase 2). Run the check where `objdump` exists before a release.
- **Bundle licence folder is loose.** The phase 2 extraction glob also copied nested licences (libvpl's test googletest, libvpx's third-party notices, AMF's Thirdparty folder) and a `.complete` marker. The packages ship only the listed files (the list the checker reads).
- **Windows: GUI and CLI checked with PATH = System32 only**, on the `.zip` and the extracted `.msi`. The `.msi` over an installed 0.1.0 is not tested (a person installs it).
- **Player checked only on the `.zip` and the extracted `.msi` by opening a pack.** Its window was captured with `PrintWindow` (one run). Not checked with the classic console host, Windows Terminal only (phase 1 item stays open).
- **Hover text** "Uses FFmpeg under the LGPL 2.1" is set in code and not captured in a screenshot.
- **macOS not built.** `make-lgpl-ffmpeg.sh native`, the `slice` with the FFmpeg folder, the `single` layout, the signing order and `merge` (which now joins the FFmpeg folders) are desk-checked only. `check_package_links` now scans every executable file and the Helpers folder's libraries. The packer's `LSMinimumSystemVersion` counts its FFmpeg programs.
- **macOS FFmpeg deployment target.** The FFmpeg bundle uses `MACOSX_DEPLOYMENT_TARGET` 11.0 (the default in `make-lgpl-ffmpeg.sh`). The packer's `LSMinimumSystemVersion` is therefore 11.0 on the Intel slice too; Rust's Intel default is 10.12. A user decision: lower the FFmpeg target or accept 11.0.
- **macOS libraries.** The slices copy the FFmpeg libraries as plain files under their major-version names (`libavcodec.63.dylib`), the names the programs load; the script starts the copied ffmpeg to prove it.
- **Linux: the FFmpeg bundle needed glibc 2.38.** Resolved: the Linux bundle is built in an Ubuntu 22.04 image (`tools/ffmpeg-linux.Dockerfile`), and the AppImage copies it after linuxdeploy has run and checks the copy (see "Linux acceptance" below).
- **Windows FFmpeg build is not byte-reproducible.** Two builds of the same sources differ, so the release workflow makes the hash list of its own build.
- **Linux AppImage with FFmpeg: built and run in containers only** (see "Linux acceptance" below).
- **Release workflow not run.** actionlint passes. The `ffmpeg-win64` job needs Docker on the Ubuntu runner, and the Windows job uses `tools/fetch-ffmpeg.ps1` on the artifact. Cache keys use the pins' hash. Untested on GitHub.
- **Workflow: the win64 build on a Linux host** skips the host run of the programs (they cannot run there). The full check runs in `make-windows-packages.ps1` on Windows.
- **Line endings.** Files edited in this phase are LF. Some tracked files in the working tree still have CRLF (`docs/manifest-format.md`, `packaging/third-party-notices/about.toml`, `tools/oracle/src/*`): not part of this phase, not changed.
- **`dist/` holds old 0.1.0 packages** and an older `nef-adv.mkv` from earlier checks (git-ignored). Delete when no longer needed.

## Phase 6: acceptance and docs

- **Not verified: installing the `.msi`.** Only an administrative extract was run (the packed copy from the extract ran the bundled FFmpeg). Installing over 0.1.0, then packing and playing from the installed folder, is open. So is a clean Windows machine or VM without Rust, ffmpeg or the VC++ runtime.
- **macOS arm64 verified 2026-12-08** (Apple M5 Pro, see phase 6 results), which closes the macOS "not built" items above except the Intel slice and `merge`. The Linux package was run in containers only (see "Linux acceptance" below), not on a physical desktop. The release workflow has not run.
- **Not verified: encoders other than those on this PC.** Intel Quick Sync (AV1, HEVC, H.264, VP9), AMD AMF, VAAPI and VideoToolbox are listed as unusable here; their options are from the encoder help only. AV1 NVENC has no device on the RTX 3060. Media Foundation HEVC is refused (`E_FAIL` on frame submit on this GPU).
- **Hover text not captured.** The automation script has no pointer step, so the tooltip on the ffmpeg label ("Uses FFmpeg under the LGPL 2.1") and on the Advanced controls was not seen in a capture.
- **Ctrl-C from a background Git Bash task** (phase 1 item) is still not re-tested. The Ctrl-C checks here used the PowerShell harness, which creates its own console.
- **Console-window watcher checked on Windows Terminal only** (phase 1 item). The classic console host was not run.
- **Resume after a version change is by design.** The encode fingerprint holds the settings, the disc and the sector ranges, not the ffmpeg binary or its arguments. The 0.1.0 work folder reused 12 of 13 segments with the bundled 9.1 build (the 13th, the 37-cell title, was unfinished and encoded again). A change to an encoder's fixed arguments alone does not re-encode finished segments (see the phase 4 item on AMF and QSV).
- **Log wording.** `encoding N of M segments` counts the segments to encode, not those still to encode after reuse: the resume run printed `encoding 13 of 13 segments` and reused 12.
- **A rejected advanced value is saved.** `advanced tune=9` was refused at Start ("Tuning: "9" is not one of 0, 1, 2") but stays in the settings file (seen in the file after the refused run; the window's message was not captured).
- **Removing the first-play title** (`--skip-title 1` with title 2 kept) fails at manifest validation with "VM dry run from first play: playback stopped before a title or menu". Correct for that disc, but the message does not suggest `--first-play`.
- **Whole-disc track padding.** The whole NEF Beginner pack adds 2449.2 s of AC3 silence (10.35 MB) to `vts1t/audio/0`, which holds the 17 s title 1 track; the timeline is 2470 s. Check whether this is intended for per-domain tracks.
- **Corpus tests and non-DVD entries.** `corpus_consistency` and `corpus_decode` fail on a folder that also holds a non-DVD ISO (`NEF Beginner Multi-ROM.iso`, "no VIDEO_TS directory"). They pass when the folder holds only the disc. The tests should skip or report such entries, not fail the run.
- **GUI cancel logs one more segment start.** After "cancel requested" the log can show `encoding <segment>` before "pack ended". ffmpeg was stopped and none was left, but the segment start is logged after the request.
- **Default-folder packages.** Rebuilt with the fixed `-OutDir` handling. Their hashes were not taken here: the Bash hook blocks `dist`, and the acceptance copies came from the same script run with `-OutDir`.

## Review follow-up (code review 2026-12-08)

- **Linux ffmpeg needs the host's libva.** `--enable-vaapi` links libva from the build host, the checks accept it from `/usr/lib`, and the lookup never falls back, so on a system without libva packing fails altogether. Fix: ship libva and libdrm in the bundle's `lib`, or leave VAAPI out. Resolved: VAAPI is left out of the Linux FFmpeg and Linux libmpv is built with `-Dvaapi=disabled`; the AppImage contains no libva or libdrm (checked in the containers, "Linux acceptance" below).

## Linux acceptance (containers)

Final AppImage: `InterDVD-0.2.0-linux-x86_64.AppImage`, SHA-256 `3f2ac6244579372abc11521e8f71aefb2594464cc08cd8af57f1a4ff5d447f86`. Run in fresh Ubuntu 22.04, Ubuntu 24.04 and Debian 13 containers under Xvfb with software rendering, no ffmpeg and no libva installed. Passed in all three: bundled ffmpeg and ffprobe report 9.1, no `--enable-gpl`, `--enable-nonfree` or `--enable-version3`; they load only the bundle's FFmpeg libraries; the player loads only libmpv's (the AppImage's `usr/lib`); `cli pack --list-encoders` lists svt-av1 as usable and does not crash; the packer encodes a test disc with SVT-AV1, every check passes and the bundled ffprobe reads the result; the packer window reports ffmpeg 9.1 (included); the player plays the packed file's first cell (position 0.76 s to 2.80 s in the log). Open:

- **Packer refuses the test disc as authored with default mux delay.** The disc's first video timestamp is 0.54 s; the packed cell start is 0.54 s and the encode then starts at 0.56 s. A plain SVT-AV1 encode with the bundled ffmpeg 9.1 (`-copyts`, no packer options) shows the same first packet at 0.56 s, so ffmpeg drops the first frame of this stream. The packer's keyframe check refuses it with "no keyframe at the start of ... (0.5400 s)", which is the right outcome. The test disc was re-authored with `-muxdelay 0 -muxpreload 0` (first I-frame at 0.04 s) and packs. Decide whether the packer should handle DVDs that start off the frame grid; real discs may do so. Handled (2026-12-12): a segment's first cell whose NAV start has no video frame (Oxford Elementary titles: NAV/audio 0.3003 s, frames 0.2336/0.2669 then 0.3670) anchors at the segment's first frame instead, with a warning; later cells keep the exact keyframe check. The Elementary disc then packs whole, audio join drift 0.0 ms.
- **Title playback of the packed test disc is not reached.** The authored menu button has no highlight area (rectangle 0,0,0,0) and a `nop` command, so button activation does nothing. This is the test disc (dvdauthor needs spumux highlight geometry), not the player. Only the menu cell was played.
- **Reasons for unusable GPU encoders were not seen on Linux.** The proof ran `--list-encoders` under `LD_DEBUG=libs`, whose process-number lines replaced the ffmpeg message (`not usable: 8703:`). Repeat without it.
- **Desktop libraries are required.** linuxdeploy blacklists libharfbuzz, libfribidi, libgpg-error, libpulse and the GL, X11 and ALSA libraries, so the AppImage relies on the desktop. The Debian 13 container failed to load libmpv until libgpg-error0 was installed. A minimal system without them will not start the player. Decide whether to bundle them.
- Not verified: a physical Linux desktop, FUSE mounting (`APPIMAGE_EXTRACT_AND_RUN=1` was used), NVENC and QSV on a GPU, the GitHub release workflow.
