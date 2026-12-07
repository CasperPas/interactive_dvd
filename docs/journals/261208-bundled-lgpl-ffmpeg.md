# 2026-12-08: bundled LGPL FFmpeg and encoder options

Packages now carry FFmpeg 9.1 (LGPL 2.1+); encoders are detected per machine; the packer has advanced encoder options.

Lessons:

- **Packages can hold old programs.** The Windows script copied from a fixed build folder while `CARGO_TARGET_DIR`
  sent the build elsewhere, so "tested" packages lacked the fixes. Found because a reported message no longer existed
  in the source. The script now asks cargo for the folder.
- **macOS loads FFmpeg libraries through symbolic links** (`libavcodec.63.dylib`). Skipping links left out the names
  that are loaded; only reading the script found it.
- **A refusal list for encoder dictionaries leaks** (`crf=`, `opencl-clbin=`, `qsv_params`). It is an allow-list now.
- **The FFmpeg build is not byte-reproducible**, so committed hashes fit one build only; CI hashes its own.
- **GUI tests overwrote the user's real settings.** Use `IDVD_GUI_SETTINGS` and `IDVD_PLAYER_SETTINGS` in every scripted run.

Open: macOS and Linux packages with FFmpeg are not built; the Linux FFmpeg needs glibc 2.38; the `.msi` has not been installed.
