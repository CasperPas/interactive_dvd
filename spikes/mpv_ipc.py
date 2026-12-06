"""Minimal synchronous mpv JSON IPC client for Windows named pipes.

A synchronous pipe handle cannot read and write concurrently, so this client never reads in
the background: every command waits for its own reply and skips interleaved event lines.
"""
import json
import os
import subprocess
import time

MPV = os.path.expanduser(r"~\scoop\apps\mpv\current\mpv.exe")


class Mpv:
    def __init__(self, media, extra_args=(), name="idvd-spike"):
        self.pipe_name = rf"\\.\pipe\{name}-{os.getpid()}"
        args = [MPV, "--idle=yes", "--pause", "--no-config", "--really-quiet",
                f"--input-ipc-server={self.pipe_name}", *extra_args]
        if media:
            args.append(str(media))
        self.proc = subprocess.Popen(args)
        self.pipe = self._connect()
        self.req = 0
        self.events = []

    def _connect(self):
        deadline = time.time() + 10
        while time.time() < deadline:
            try:
                return open(self.pipe_name, "r+b", buffering=0)
            except OSError:
                time.sleep(0.05)
        raise TimeoutError("mpv IPC pipe did not appear")

    def command(self, *args):
        self.req += 1
        msg = {"command": list(args), "request_id": self.req}
        self.pipe.write((json.dumps(msg) + "\n").encode())
        while True:
            line = self.pipe.readline()
            if not line:
                raise ConnectionError("mpv closed the pipe")
            obj = json.loads(line)
            if obj.get("request_id") == self.req:
                if obj.get("error") != "success":
                    raise RuntimeError(f"{args}: {obj.get('error')}")
                return obj.get("data")
            if "event" in obj:
                self.events.append(obj)

    def get(self, prop):
        try:
            return self.command("get_property", prop)
        except RuntimeError:
            return None

    def set(self, prop, value):
        return self.command("set_property", prop, value)

    def wait_until(self, predicate, timeout=5.0, interval=0.005):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if predicate():
                return True
            time.sleep(interval)
        return False

    def wait_seek_done(self, timeout=5.0):
        time.sleep(0.02)
        return self.wait_until(lambda: self.get("seeking") is False
                               and self.get("time-pos") is not None, timeout)

    def close(self):
        try:
            self.command("quit")
        except (OSError, ConnectionError, RuntimeError):
            pass
        try:
            self.pipe.close()
        except OSError:
            pass
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
