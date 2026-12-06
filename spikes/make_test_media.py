"""Generate the synthetic test file used by the playback spikes.

Layout (written to spikes/out/):
  - SEGMENTS segments of SEG_FRAMES frames each at FPS, each a different background colour,
    encoded separately (so every segment starts on a keyframe) and joined by stream copy.
  - Every frame carries its global frame number twice: as burned-in text and as a
    pixel-coded binary counter (BITS boxes on the top row, white = 1, black = 0), plus an
    always-white and an always-black reference box used as the decode threshold.
  - Two AC3 audio tracks that each cover only part of the timeline:
      track "early" (440 Hz) covers segments [0, SPLIT), track "late" (880 Hz) covers [SPLIT, SEGMENTS).

Usage: python make_test_media.py
"""
import pathlib
import subprocess

FPS = 25
SEG_FRAMES = 25
SEGMENTS = 12
SPLIT = 6
W, H = 640, 360
BITS = 12
BOX = 24
STEP = 36
X0, Y0 = 8, 8
COLOURS = ["red", "green", "blue", "yellow", "magenta", "cyan",
           "orange", "purple", "brown", "pink", "olive", "navy"]
FONT = "C\\:/Windows/Fonts/arialbd.ttf"

OUT = pathlib.Path(__file__).resolve().parent / "out"


def box_x(bit: int) -> int:
    """Left edge of the box for a counter bit (bit 0 = least significant)."""
    return X0 + (bit + 2) * STEP


def segment_filter(seg: int) -> str:
    offset = seg * SEG_FRAMES
    parts = [
        f"color=c={COLOURS[seg]}:s={W}x{H}:r={FPS}:d={SEG_FRAMES / FPS}[bg]",
        f"testsrc=s=320x180:r={FPS}:d={SEG_FRAMES / FPS}[ts]",
        "[bg][ts]overlay=160:120[v0]",
    ]
    chain = "[v0]"
    # Reference boxes: white at slot 0, black at slot 1.
    chain += f"drawbox=x={X0}:y={Y0}:w={BOX}:h={BOX}:c=white:t=fill,"
    chain += f"drawbox=x={X0 + STEP}:y={Y0}:w={BOX}:h={BOX}:c=black:t=fill,"
    for bit in range(BITS):
        x = box_x(bit)
        chain += f"drawbox=x={x}:y={Y0}:w={BOX}:h={BOX}:c=black:t=fill,"
        chain += (f"drawbox=x={x}:y={Y0}:w={BOX}:h={BOX}:c=white:t=fill:"
                  f"enable='mod(floor((n+{offset})/{2 ** bit}),2)',")
    chain += (f"drawtext=fontfile='{FONT}':text='%{{eif\\:n+{offset}\\:d}}':"
              f"x=20:y=60:fontsize=48:fontcolor=white:box=1:boxcolor=black")
    parts.append(chain + "[v]")
    return ";\n".join(parts)


def run(args):
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args], check=True)


def main():
    OUT.mkdir(exist_ok=True)
    concat_lines = []
    for seg in range(SEGMENTS):
        script = OUT / f"seg{seg:02d}.filter"
        script.write_text(segment_filter(seg), encoding="utf-8")
        seg_file = OUT / f"seg{seg:02d}.mkv"
        run(["-filter_complex_script", str(script), "-map", "[v]",
             "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-bf", "2",
             "-pix_fmt", "yuv420p", "-force_key_frames", "0", str(seg_file)])
        concat_lines.append(f"file '{seg_file.as_posix()}'")
    (OUT / "concat.txt").write_text("\n".join(concat_lines) + "\n", encoding="utf-8")

    split_s = SPLIT * SEG_FRAMES / FPS
    total_s = SEGMENTS * SEG_FRAMES / FPS
    run(["-f", "lavfi", "-i", f"sine=f=440:d={split_s}", "-c:a", "ac3", "-ac", "2",
         str(OUT / "audio_early.ac3")])
    run(["-f", "lavfi", "-i", f"sine=f=880:d={total_s - split_s}", "-c:a", "ac3", "-ac", "2",
         str(OUT / "audio_late.ac3")])
    run(["-f", "concat", "-safe", "0", "-i", str(OUT / "concat.txt"),
         "-i", str(OUT / "audio_early.ac3"),
         "-itsoffset", str(split_s), "-i", str(OUT / "audio_late.ac3"),
         "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c", "copy",
         "-metadata:s:a:0", "title=early", "-metadata:s:a:0", "language=eng",
         "-metadata:s:a:1", "title=late", "-metadata:s:a:1", "language=fre",
         str(OUT / "test.mkv")])
    print(f"wrote {OUT / 'test.mkv'}: {SEGMENTS} segments x {SEG_FRAMES} frames @ {FPS} fps")


if __name__ == "__main__":
    main()
