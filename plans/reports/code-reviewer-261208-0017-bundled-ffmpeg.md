# Code review: feat/bundled-lgpl-ffmpeg against main

Scope: `git diff main...HEAD` without plans and binaries. Verdict: no critical defect; fix 1 and 2 before release, 3 and 4 before the Mac run. `cargo clippy -D warnings` and `cargo fmt --check` pass. `cargo test --workspace`: 304 passed, 0 failed.

## High

### 1. An unfinished x265 pack from 0.1.0 cannot be resumed with Resume
`crates/dvd-packer-gui/src/app.rs:109-135` (`resume`)

- Situation: 0.1.0 `Balanced Upscale` (x265), ffmpeg found on PATH. The saved job has `ffmpeg: None`. In 0.2.0 `None` means the bundled copy first, which has no x265.
- Result: Resume fails with "started with the encoder x265 from the included ffmpeg. Choose that ffmpeg": wrong, it came from PATH. After the user chooses their own ffmpeg, the check passes (it looks at the window's tools), but `start(record)` still runs with `record.ffmpeg = None`, so `PackJob` uses the bundled copy and fails again. Every Resume click loops.
- Workaround: press Start instead of Resume after choosing ffmpeg (same output and work folder).
- Fix: in `resume`, set `record.ffmpeg = settings.ffmpeg` when the record has none. For `None`, word the message "choose an ffmpeg that has this encoder".
- Breaks the plan's "unfinished packs still resume". The acceptance run only used SVT-AV1.

## Medium

### 2. Ways past the extra-option refusals
`crates/dvd-transcode/src/extra_option_refusals.rs`, `encoder_reserved_names.rs`, `encoder_options.rs:17`

a. **Writes files.** `x264-params=opencl=1:opencl-clbin=NAME` (own ffmpeg with x264, OpenCL GPU). No pattern matches these keys. Run directly in ffmpeg here: an existing `victim.mkv` in the current folder was overwritten with 465 KB of OpenCL cache. The current folder is TEMP in the probe and the work folder in the pack. `opencl=1` alone probably writes x264's default cache file too (not run).
b. **Reads files.** `x265-params=film-grain=NAME` opens NAME (x265 4.0 tried to open it here).
c. **Unchecked dictionary.** `qsv_params` is listed by the Quick Sync encoders, is not in `PARAM_OPTIONS`, and passes whole. FFmpeg 9.1 `qsvenc.c:1748` hands each key to `SetParameter` on the encoder's parameters, so it reaches GOP and IDR settings. Read in source, no Intel GPU here.
d. **Overrides what InterDVD sets.** Dictionary keys are compared only with dictionary keys InterDVD writes, not with its flags. Measured with the Quality flag at 24: `svtav1-params=crf=60` 260 KB -> 13 KB; `preset=13` and `rc=1:tbr=200` take effect; `x265-params=crf=50` 108 KB -> 10 KB. Aliases: libvpx `speed` (changes the output after `-cpu-used`), and `quality` (deadline); NVENC `highbitdepth=1` turned 8-bit output into yuv420p10le. From the option lists only: AMF `preset` (= quality), `bitdepth`; AMF and QSV `skip_frame`.

Keyframes: none of these breaks a cell start silently. `segment_encoder.rs` checks every cell start to 1.5 ms after each segment, so the pack fails late instead.

Fix: allow-list dictionary keys per encoder; a refusal list cannot keep up with x264/x265/SVT. Minimum: refuse `opencl*`, `film_grain` for x265, `qsv_params`, `skip_frame`, `highbitdepth`, `bitdepth`; refuse `crf qp bitrate rc tbr preset` in all three dictionaries; reserve the aliases. Also compare `PARAM_OPTIONS` after `normalize` (`x265_params` skips `check_params` today; harmless only because ffmpeg should reject that spelling).

### 3. A fix to the FFmpeg script is ignored on rerun (affects the Mac run)
`tools/make-lgpl-ffmpeg.sh`, `stamp_of` / `.built-*`

- Stamps hold no version or flags and are written before `check-lgpl-ffmpeg.sh` runs. If the check fails on the Mac and the configure flags or pins are then fixed, the rerun finds `.built-ffmpeg` and `PREFIX/bin`, builds nothing and fails the same way. The handoff says to rerun the same command. `IDVD_FFMPEG_FRESH` only clears the Docker volume.
- A later pin change also keeps old binaries in a kept work folder or volume, while the source archive and SOURCE.txt name the new version: an LGPL source mismatch.
- Fix: put a hash of the pins and script in the stamp name, and honour FRESH on macOS. For now tell the Mac user: `rm -rf ~/ffmpeg-build-native ~/idvd-ffmpeg` before a retry after a script change.

### 4. Handoff lacks cargo-about
`plans/261207-1356-.../macos-build-handoff.md` step 1; `packaging/macos/make-macos-dmg.sh` `make_dmg`

- Step 6 runs `cargo about generate`; step 1 does not install it. Without it step 6 stops after the long builds. (The user may have it from the earlier .dmg.)
- Fix: add `cargo install cargo-about --locked --features cli`.

### 5. Choosing a preset or resuming leaves the Extra options box out of step
`crates/dvd-packer-gui/src/app_state_updates.rs:112` (`select_preset`), same file `tools_probed`, `app.rs` `resume`

- All three replace `settings.video` but not `advanced_extra`. After a preset, the box still shows the old lines, which are not sent to ffmpeg. If the new encoder refuses a line, Start stops with "Advanced options: ...". After Resume the box hides the resumed extras, and the next edit drops them.
- Fix: set `advanced_extra = extra_text_of(&video)` wherever `settings.video` is replaced.

### 6. The 10 s probe limit can refuse a valid slow preset
`crates/dvd-transcode/src/job.rs:65-74`, `encoder_probe.rs:26`

- With any advanced option set, Start encodes one second at the chosen speed and refuses the pack after 10 s. Without options it probes the default speed, so the same preset works.
- Measured for the encode, SVT-AV1 preset 0, 10-bit: 3.9 s on all 32 threads, 5.4 s limited to 4 logical CPUs of this fast PC. A CPU half as fast exceeds 10 s: "timed out after 10 s". Not reproduced at 10 s here.
- Fix: 60 s or more in `probe_settings` (it is cancellable); keep 10 s for detection.

### 7. Release publish step will probably fail
`.github/workflows/release.yml`, `publish`

- It downloads every artifact merged into `dist`, including the macOS slices and now `ffmpeg-win64`, then runs `gh release create ... dist/*`. `dist` then holds folders (`bin`, `lib`, `licences`), which gh cannot upload. The slices were already in main; this branch adds more. Not run.
- Fix: download only `windows`, `macos`, `linux`, `ffmpeg-sources`, or list the file extensions.

## Low

8. **Detection is not stopped when the window closes.** `loaded_data.rs` `ToolsInfo::probe` and `worker.rs` `run_settings_test` use a token nobody cancels; `on_exit` stops only the pack. A normal probe ends by itself; an ffmpeg stuck in a driver loses its 10 s limit and stays. Fix: one token in `Worker`, cancelled and joined in `shutdown`.
9. **10-bit can be stuck on.** `panels/video_tab.rs`: saved `ten_bit: true` with an encoder that fails 10-bit here shows a ticked, disabled box; Start says "turn 10-bit off". Way out: pick another encoder and come back. Fix: clear `ten_bit` in `tools_probed`.
10. **SVT-AV1 failures can show a log line as the reason.** SVT prints about 20 `Svt[info]` lines to stderr even with `-v error`; `first_message` takes the first of the last 12. Fix: skip lines starting `Svt[info]`, or set `SVT_LOG=1` for the child.
11. **"Works with this encoder" survives a change of ffmpeg.** `TestState::outcome_for` compares only the settings. Fix: reset in `UseFfmpeg`.
12. **Linux ffmpeg needs the host's libva.** `--enable-vaapi` links it (builder has libva-dev), the checks accept it from `/usr/lib`, and the lookup never falls back, so on a system without libva packing fails altogether. Inferred from the scripts. Fix: ship libva/libdrm in the bundle's lib, or leave VAAPI out.

## Areas checked

- **(a) Acceptance criteria.** "Advanced options: bad value refused before start": met except finding 2. "0.1.0 work folder resumes": met for SVT-AV1, not for x265 through Resume (1). The others: no contrary evidence in code; the open ones stay open as the plan says.
- **(b) Regressions.** Clean apart from 1, 5, 9. Arguments of the nine old encoders match main except the AMF/QSV changes in the backlog. `advanced` is left out of the JSON when empty, so default fingerprints and old settings files are unchanged.
- **(d) Processes.** Pipes, kill-and-reap and time limits: clean; both pipes are drained on threads. Detection races: clean, results carry a request number and the buttons are off while checking. Only 8 is open.
- **(e) LGPL.** Clean: no gpl/nonfree/version3 in the shipped Windows `-buildconf`, shared replaceable libraries, licence texts and SOURCE.txt in all three packages, source archive published. Risk only through 3. A .dmg handed out by hand must be accompanied by `ffmpeg-sources-9.1.tar.xz`.
- **(f) macOS by reading.** Apart from 3 and 4, nothing found that fails: bash 3.2 arrays and BSD tar/find/awk use are fine; `--install-name-dir`, VideoToolbox under `--disable-autodetect` and libvpx `arm64-darwin23-gcc` exist in the pinned sources; rpath/install names, major-version dylib copies, signing order and the link check are consistent. It downloads the 624 MB AMF archive on the Mac only for a licence text, and puts `ffmpeg-downloads` and `ffmpeg-build-native` in the home folder.

## Not checked

Anything on a Mac or Linux; Intel/AMD hardware; the GUI; a real pack, resume or cancel (read only); the release workflow. libvpx's inner `configure.sh` (the Bash hook blocks its path), so its handling of the 11.0 deployment target is unread. Finding 2 was run in ffmpeg directly; acceptance by InterDVD's checker is from reading it.

## Questions

1. Should extra dictionary keys be an allow-list (safer, fewer options) or a longer refusal list?
