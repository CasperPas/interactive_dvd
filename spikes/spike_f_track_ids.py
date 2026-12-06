"""Find which mpv track-list field equals the Matroska TrackNumber.

Builds a file whose track types interleave (video, audio, subtitle, audio) so that per-type
order and Matroska track number differ, then compares mkvinfo TrackNumber with mpv track-list.
"""
import re
import subprocess

from make_test_media import OUT
from mpv_ipc import Mpv

F = OUT / "spike_f"


def main():
    F.mkdir(parents=True, exist_ok=True)
    srt = F / "subs.srt"
    srt.write_text("1\n00:00:01,000 --> 00:00:03,000\nhello\n", encoding="utf-8")
    media = F / "interleaved.mkv"
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y",
                    "-i", str(OUT / "test.mkv"), "-i", str(srt),
                    "-map", "0:v", "-map", "0:a:0", "-map", "1:s", "-map", "0:a:1",
                    "-c", "copy", "-c:s", "srt", str(media)], check=True)
    info = subprocess.run(["mkvinfo", str(media)], capture_output=True, text=True, check=True).stdout
    numbers = re.findall(r"Track number: (\d+).*?Track type: (\w+)", info, re.S)
    print("mkvinfo TrackNumber/type:", numbers)

    mpv = Mpv(media, ["--vo=null", "--ao=null"])
    try:
        mpv.wait_until(lambda: mpv.get("duration") is not None, timeout=10)
        for t in mpv.get("track-list"):
            print({k: t.get(k) for k in ("type", "id", "src-id", "ff-index", "main-selection", "title", "lang")})
        print("metadata:", mpv.get("metadata"))
        print("file-format:", mpv.get("file-format"))
    finally:
        mpv.close()


if __name__ == "__main__":
    main()
