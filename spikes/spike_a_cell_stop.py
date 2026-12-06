"""Measure which mpv stop mechanism holds exactly the last frame of a segment.

For each mechanism: ITER times pick a segment, start playback at its first frame, let the
mechanism stop playback at the segment end, screenshot the held frame (video only, source
resolution) and decode the burned-in frame counter. Expected frame = last frame of the segment.

Usage: python spike_a_cell_stop.py [mechanism ...]
"""
import collections
import json
import random
import sys
import time

from frame_code import decode_frame_number
from make_test_media import FPS, OUT, SEG_FRAMES, SEGMENTS
from mpv_ipc import Mpv

ITER = 50
MEDIA = OUT / "test.mkv"
SHOTS = OUT / "spike_a"
MPV_ARGS = ["--keep-open=yes", "--hr-seek=yes", "--aid=no", "--vo=gpu",
            "--geometry=640x360", "--osd-level=0"]


def seg_bounds(seg):
    return seg * SEG_FRAMES / FPS, (seg + 1) * SEG_FRAMES / FPS


def stopped(mpv):
    return mpv.get("pause") is True or mpv.get("eof-reached") is True


def run_end_runtime(mpv, seg):
    """Set the `end` property at runtime, seek to the segment start, play until mpv pauses."""
    start, end = seg_bounds(seg)
    mpv.set("pause", True)
    mpv.set("end", f"{end}")
    mpv.command("seek", start, "absolute+exact")
    mpv.wait_seek_done()
    mpv.set("pause", False)
    mpv.wait_until(lambda: stopped(mpv), timeout=5)


def run_loadfile_end(mpv, seg):
    """Reload the file with per-file start/end options; keep-open holds the end frame."""
    start, end = seg_bounds(seg)
    mpv.command("loadfile", str(MEDIA), "replace", -1, f"start={start},end={end},pause=no")
    time.sleep(0.05)
    mpv.wait_until(lambda: mpv.get("time-pos") is not None, timeout=5)
    mpv.wait_until(lambda: stopped(mpv), timeout=5)


def run_ab_loop(mpv, seg):
    """A-B loop on the segment; the client pauses as soon as it sees the loop jump back."""
    start, end = seg_bounds(seg)
    mpv.set("pause", True)
    mpv.set("ab-loop-a", start)
    mpv.set("ab-loop-b", end)
    mpv.command("seek", start, "absolute+exact")
    mpv.wait_seek_done()
    mpv.set("pause", False)
    last = start
    deadline = time.time() + 5
    while time.time() < deadline:
        pos = mpv.get("time-pos")
        if pos is not None and pos < last - 0.2:
            break
        last = pos if pos is not None else last
    mpv.set("pause", True)


def run_poll(mpv, seg):
    """Baseline: the client polls time-pos and pauses once it reaches the segment end."""
    start, end = seg_bounds(seg)
    mpv.set("pause", True)
    mpv.command("seek", start, "absolute+exact")
    mpv.wait_seek_done()
    mpv.set("pause", False)
    last_frame_pts = end - 1 / FPS
    mpv.wait_until(lambda: (mpv.get("time-pos") or 0) >= last_frame_pts - 1e-3, timeout=5, interval=0.002)
    mpv.set("pause", True)


MECHANISMS = {"end_runtime": run_end_runtime, "loadfile_end": run_loadfile_end,
              "ab_loop": run_ab_loop, "poll_time_pos": run_poll}


def measure(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    mpv = Mpv(MEDIA, MPV_ARGS)
    rng = random.Random(1234)
    results = []
    try:
        mpv.wait_until(lambda: mpv.get("duration") is not None, timeout=10)
        for i in range(ITER):
            seg = rng.randrange(0, SEGMENTS - 1)
            t0 = time.time()
            MECHANISMS[name](mpv, seg)
            elapsed = round(time.time() - t0, 3)
            time.sleep(0.15)
            shot = SHOTS / f"{name}_{i:02d}.png"
            mpv.command("screenshot-to-file", str(shot), "video")
            frame = decode_frame_number(shot)
            expected = (seg + 1) * SEG_FRAMES - 1
            results.append({"seg": seg, "expected": expected, "got": frame,
                            "delta": frame - expected, "time_pos": mpv.get("time-pos"),
                            "elapsed_s": elapsed})
            if name == "ab_loop":
                mpv.set("ab-loop-a", "no")
                mpv.set("ab-loop-b", "no")
    finally:
        mpv.close()
    deltas = collections.Counter(r["delta"] for r in results)
    exact = deltas.get(0, 0)
    times = sorted(r["elapsed_s"] for r in results)
    print(f"{name}: exact {exact}/{len(results)}; delta histogram {dict(sorted(deltas.items()))}; "
          f"elapsed min/median/max {times[0]}/{times[len(times) // 2]}/{times[-1]} s")
    (OUT / f"spike_a_{name}.json").write_text(json.dumps(results, indent=1))
    return results


if __name__ == "__main__":
    for mech in sys.argv[1:] or list(MECHANISMS):
        measure(mech)
