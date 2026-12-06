"""Render one subtitle frame from the spike C files and compare subtitle colours.

Reference = ffmpeg dvdsub decoder fed the PGC palette via -ifo_palette (palette-correct).
Candidates = mpv screenshots (video + subtitles) of direct.mkv and withpal.mkv.
Usage: python spike_c_render.py <VTS IFO> <work dir> <time s>
"""
import collections
import pathlib
import subprocess
import sys
import time

from PIL import Image, ImageChops

from mpv_ipc import Mpv


def top_colours(img, box, n=4):
    """Most common colours inside the box that differ from the plain video frame."""
    return collections.Counter(img.crop(box).getdata()).most_common(n)


def main(ifo, work, t):
    work = pathlib.Path(work)
    plain = work / "plain.png"
    ref = work / "ref.png"
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-ss", t, "-i",
                    str(work / "direct.mkv"), "-map", "0:v", "-frames:v", "1", str(plain)], check=True)
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-ifo_palette", ifo,
                    "-i", str(work / "direct.mkv"), "-filter_complex", "[0:v][0:s]overlay[v]",
                    "-map", "[v]", "-ss", t, "-frames:v", "1", str(ref)], check=True)
    shots = {"ref_ffmpeg_ifo_palette": ref}
    for name in ("direct", "withpal"):
        mpv = Mpv(work / f"{name}.mkv", ["--vo=gpu", "--sid=1", "--aid=no", "--hr-seek=yes"])
        try:
            mpv.wait_until(lambda: mpv.get("duration") is not None, timeout=10)
            mpv.command("seek", float(t), "absolute+exact")
            mpv.wait_seek_done()
            time.sleep(0.5)
            shot = work / f"mpv_{name}.png"
            mpv.command("screenshot-to-file", str(shot), "subtitles")
            shots[f"mpv_{name}"] = shot
        finally:
            mpv.close()
    base = Image.open(plain).convert("RGB")
    diff_box = ImageChops.difference(base, Image.open(ref).convert("RGB")).getbbox()
    print("subtitle bbox (from reference vs plain):", diff_box)
    for name, path in shots.items():
        img = Image.open(path).convert("RGB").resize(base.size)
        print(f"{name}: {img.size} top colours in bbox {top_colours(img, diff_box)}")


if __name__ == "__main__":
    main(*sys.argv[1:4])
