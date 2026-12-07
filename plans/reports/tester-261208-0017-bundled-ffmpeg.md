# Test report: feat/bundled-lgpl-ffmpeg (2026-12-08)

Scope: Windows 11, full workspace. No source edits, no commits, no Docker, no GUI/player runs. CARGO_TARGET_DIR=C:/Users/Caspe/Projects/idvd-build-new.
Diff vs main: 114 files, +7661/-670. Mode: full suite (requested), not diff-aware.

## Command results

| Check | Result |
|---|---|
| `cargo fmt --all --check` | PASS, exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS, 0 warnings |
| `cargo test --workspace --locked` (run 1) | PASS: 304 passed, 0 failed, 0 ignored (69 result blocks) |
| `IDVD_FFMPEG=.../out-clean/ffmpeg-win64/bin cargo test -p dvd-transcode --test encoder_option_names_real_ffmpeg` | PASS: 1/1, "51 option names checked against ffmpeg 9.1", 0.69 s |
| `cargo test --workspace --locked` (run 2, flakiness) | PASS: 304 passed, 0 failed. Same test set, same names; only timings differ |
| `cargo deny check licenses` | PASS: "licenses ok" |
| `bash -n` on tracked .sh in tools/ and packaging/ (7 files) | PASS: make-lgpl-ffmpeg.sh, check-lgpl-ffmpeg.sh, ffmpeg-pins.sh, make-lgpl-libmpv.sh, oracle/build.sh, linux/make-linux-appimage.sh, macos/make-macos-dmg.sh |
| `actionlint .github/workflows/release.yml` | PASS, exit 0, no output (actionlint 1.17.1) |

Note: `trace-diff.py` and `.ps1` files not in scope of the bash check.

## Failed tests

None.

## Flaky tests

None seen in 2 runs. Test set identical.

## Performance

- Run 2 wall time 9.8 s (incremental build).
- Slowest test binary: `dvd-parser/backup_fallback_and_malformed_input`, 7.11 s. Not changed on this branch (dvd-parser untouched).
- All other binaries < 0.1 s per test.

## Build status

Clean. No clippy or fmt warnings. Dependencies resolve with `--locked`.

## Test gaps (verified by reading tests and source)

Covered well:
- Bundled lookup order: `ffmpeg_locator.rs` tests (explicit > bundled > system search; bundled that fails to start is named in error; no system search when bundled exists). `bundled_ffmpeg.rs` tests candidate folders per OS. `ffmpeg_path_search.rs` tests PATH/Homebrew order.
- Refused options: `tests/extra_encoder_options_hostile.rs` (10 tests: keyframe movers, file I/O, codec/pixel/input keys, malformed input, duplicates of managed options, dictionary-hidden options) and `advanced_encoder_arguments.rs:166` (unknown options and bad values).
- Default fingerprint unchanged: `job_segments.rs:216` `default_encode_fingerprint_is_pinned`.
- Encoder argument pins: `encoder_argument_pins.rs` (9 codec/encoder sets).
- Work folder bound to a disc: `work_dir_source_binding.rs` (same disc resumes, other disc refused, folder without record refused unless empty).

Gaps that matter:

1. **Cancellation during encoder detection: no test, and not wired in GUI.** `encoder_probe.rs:127,138` returns `Cancelled` correctly, but no test cancels mid-probe. `loaded_data.rs:68` (GUI `ToolsInfo::probe`) calls `probe_encoders(..., &CancelToken::new())`, so the GUI cannot cancel detection. CLI passes its own token (`pack.rs:25,27`). Probe timeout is only tested as text (`encoder_verdict.rs:161`), not as a real run.
2. **Old GUI settings file (0.1.0 `packer-gui.json`) not tested.** `progress_and_settings.rs:105` only round-trips a file written by the new code and checks corrupt JSON. `GuiSettings` and `VideoSettings` use `#[serde(default)]` on new fields, but no test loads JSON without `advanced`/`extra` keys. Compatibility rests on serde defaults alone.
3. **Old work folders: behavior intentional, but corrupt-record path untested.** Folder without `source.json` is refused (`work_dir_source_binding.rs:74`, documented in `docs/user-guide.md:66`). A `source.json` that fails to parse is also refused (`source_fingerprint.rs` `claim_work_dir`, `map_err(in_use)`), with no test.
4. **Default fingerprint: covered for default settings only.** No test pins the fingerprint for a non-default advanced option set, and the AMF/QSV fingerprint question is open (see backlog, not decided).
5. **Probe temp-file cleanup on refusal/cancel: no test.** `encoder_probe.rs` `RemoveOnDrop` is untested. Low risk.
6. **`ToolsInfo.unavailable` (GUI, new field): no test** for the reason text shown for not-listed, refused, or timed-out encoders.
7. **GUI panels untested:** `panels/advanced_video.rs` (194 lines), `panels/ffmpeg_status.rs`, `panels/video_tab.rs`. Only `advanced_choices.rs` state logic has tests (`tests/advanced_choices.rs`, 8 tests). Low priority; UI.
8. **`current_program_dir()` untested** (`bundled_ffmpeg.rs:32`). The candidate function is tested pure; the real program-dir resolution is not. Low.

Not checked (scope): macOS and Linux paths (only Windows run). Installing the `.msi` and clean-machine checks are open per backlog.

## Recommendations (priority order)

1. Add a `probe_codecs` test with a pre-cancelled or mid-run cancelled token expecting `Cancelled` and no verdict. Decide whether GUI should pass a real cancel token (gap 1).
2. Add a settings test that loads a 0.1.0-format `packer-gui.json` (no new keys) and asserts it parses with defaults kept.
3. Add a test that a corrupt `source.json` gives the "not made for this disc" error.
4. Add a fingerprint pin for one non-default advanced option set, after the AMF/QSV decision.
5. Optional: unit test for `ToolsInfo.unavailable` reasons.

## Unresolved questions

- Should the GUI allow cancelling encoder detection? Code passes `CancelToken::new()` at `loaded_data.rs:68`; intent not documented in code.
- AMF/QSV fingerprint decision (`plans/261207-1356-bundled-lgpl-ffmpeg-and-encoder-options/backlog.md:29`): still open.
- Should corrupt `source.json` be reported differently from "not made for this disc"?
