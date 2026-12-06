"""Sparse audio tracks in VLC, driven over the rc interface on a local TCP port.

test.mkv: audio track "early" has data in [0, 6) s, "late" in [6, 12) s. Each scenario starts a
fresh VLC (real audio output at zero gain, so timing is real but silent) at a start time with a
given audio track, samples the clock, optionally switches track, and samples again.
The rc interface reports whole seconds only: this detects stalls and collects log warnings; it
cannot hear audio glitches.
"""
import collections
import re
import socket
import subprocess
import sys
import time

from make_test_media import OUT

VLC = r"C:\Program Files\VideoLAN\VLC\vlc.exe"
PORT = 42127
# test_padded.mkv = same file with the early track padded with trailing AC3 silence to the end.
MEDIA = OUT / (sys.argv[1] if len(sys.argv) > 1 else "test.mkv")


class Rc:
    def __init__(self, log, audio_track, start):
        self.proc = subprocess.Popen([VLC, "-I", "rc", f"--rc-host=127.0.0.1:{PORT}", "--rc-quiet",
                                      "--vout=dummy", "--gain=0", "--no-video-title-show",
                                      "--file-logging", f"--logfile={log}", "--log-verbose=2",
                                      f"--audio-track={audio_track}", f"--start-time={start}",
                                      "--play-and-exit", str(MEDIA)])
        deadline = time.time() + 15
        while True:
            try:
                self.sock = socket.create_connection(("127.0.0.1", PORT), timeout=2)
                break
            except OSError:
                if time.time() > deadline:
                    raise
                time.sleep(0.2)
        self.sock.settimeout(0.3)

    def cmd(self, line, wait=0.1):
        self.sock.sendall((line + "\n").encode())
        time.sleep(wait)
        out = b""
        try:
            while True:
                chunk = self.sock.recv(65536)
                if not chunk:
                    break
                out += chunk
        except socket.timeout:
            pass
        return out.decode(errors="replace")

    def time_s(self):
        m = re.findall(r"^\s*(\d+)\s*$", self.cmd("get_time"), re.M)
        return int(m[-1]) if m else None

    def close(self):
        try:
            self.cmd("quit")
        except OSError:
            pass
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()


def trace(rc, seconds):
    """(wall seconds since trace start, VLC time) every ~0.5 s."""
    values, start = [], time.time()
    while time.time() - start < seconds:
        try:
            values.append((round(time.time() - start, 1), rc.time_s()))
        except OSError:
            values.append((round(time.time() - start, 1), "vlc exited"))
            break
        time.sleep(0.4)
    return values


def run(n, label, track_index, start, switch_index=None, play=3.0):
    log = OUT / f"spike_d_vlc_{n}.log"
    rc = Rc(log, track_index, start)
    try:
        time.sleep(1.0)
        listing = rc.cmd("atrack", 0.3)
        ids = [int(x) for x in re.findall(r"^\|\s*(\d+)\s*-", listing, re.M)]
        result = f"{label}: {trace(rc, play)}"
        if switch_index is not None and ids:
            rc.cmd(f"atrack {ids[switch_index]}")
            result += f"\n    -> switch to track index {switch_index}: {trace(rc, 2.0)}"
    finally:
        rc.close()
    keys = ("too late", "discontinuity", "underflow", "drift", "stalled", "deadlock",
            "dropping", "main error", "using audio output module", "audio output failed")
    hits = collections.Counter(ln.strip()[:100] for ln in log.read_text(errors="replace").splitlines()
                               if any(k in ln.lower() for k in keys))
    print(result)
    print(f"    log lines of interest: {dict(hits)}")


def main():
    run(1, "late track, start in its gap (2 s)", 1, 2, switch_index=0)
    run(2, "early track, start in its gap (7 s)", 0, 7, switch_index=1, play=2.0)
    run(3, "late track, play across its start (4 -> 7)", 1, 4)
    run(4, "early track, play across its end (4 -> 7)", 0, 4)
    run(5, "late track, start in data (7 s)", 1, 7)


if __name__ == "__main__":
    main()
