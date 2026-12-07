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
