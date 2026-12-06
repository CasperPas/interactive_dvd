"""Sparse audio tracks in mpv: seek into ranges where the selected track has no data, switch
tracks, and play across the point where a track's data starts.

test.mkv: audio track 1 ("early") has data in [0, 6) s, audio track 2 ("late") in [6, 12) s.
For each scenario it records whether the clock advances in real time and whether audio is
actually being output (audio-pts advancing), plus warnings from the mpv log.
"""
import time

from make_test_media import OUT
from mpv_ipc import Mpv

LOG = OUT / "spike_d_mpv.log"


def sample(mpv, seconds=1.5):
    t0, wall0 = mpv.get("time-pos"), time.time()
    trace = []  # (time-pos, audio-pts) every 0.25 s
    while time.time() - wall0 < seconds:
        time.sleep(0.25)
        tp, ap = mpv.get("time-pos"), mpv.get("audio-pts")
        trace.append((round(tp, 2) if tp is not None else None, round(ap, 2) if ap is not None else None))
    t1 = mpv.get("time-pos")
    return {"clock_rate": round((t1 - t0) / (time.time() - wall0), 2) if t0 is not None and t1 is not None else None,
            "time_pos/audio_pts": trace,
            "aid": mpv.get("aid"), "core_idle": mpv.get("core-idle"),
            "paused_for_cache": mpv.get("paused-for-cache")}


def scenario(mpv, label, aid, seek_to, switch_to=None, play=1.5):
    mpv.set("pause", True)
    mpv.set("aid", aid)
    mpv.command("seek", seek_to, "absolute+exact")
    mpv.wait_seek_done()
    mpv.set("pause", False)
    first = sample(mpv, play)
    print(f"{label}: {first}")
    if switch_to is not None:
        mpv.set("aid", switch_to)
        print(f"{label} -> switch aid={switch_to}: {sample(mpv, play)}")


def main():
    mpv = Mpv(OUT / "test.mkv", ["--vo=null", "--ao=null", "--keep-open=yes",
                                 f"--log-file={LOG}", "--msg-level=all=v"])
    try:
        mpv.wait_until(lambda: mpv.get("duration") is not None, timeout=10)
        scenario(mpv, "late track, seek into its gap (2.0)", 2, 2.0, switch_to=1)
        scenario(mpv, "early track, seek into its gap (8.0)", 1, 8.0, switch_to=2)
        scenario(mpv, "late track, play across its start (4.5 -> 6.0+)", 2, 4.5, play=3.0)
        scenario(mpv, "early track, play across its end (4.5 -> 6.0+)", 1, 4.5, play=3.0)
        scenario(mpv, "late track, seek into data (7.0)", 2, 7.0)
    finally:
        mpv.close()
    warnings = [ln.strip() for ln in LOG.read_text(errors="replace").splitlines()
                if any(k in ln.lower() for k in ("underrun", "desync", "error", "a-v", "no audio",
                                                 "eof", "audio stream ended"))]
    print(f"log lines of interest ({len(warnings)}):")
    for ln in warnings[:25]:
        print("  ", ln[:160])


if __name__ == "__main__":
    main()
