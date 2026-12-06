"""One ffmpeg call muxing ~40 inputs: video, per-(domain, stream) sparse audio tracks with
per-input -itsoffset, chapters and global tags from an ffmetadata file, and 4 attachments.

Each of the SEGMENTS synthetic segments acts as one "domain" with STREAMS audio streams whose
data covers only that segment's time range. Then checks the result with ffprobe and mkvinfo.
"""
import json
import subprocess
import zipfile

from make_test_media import FPS, OUT, SEG_FRAMES, SEGMENTS

STREAMS = 3
B = OUT / "spike_b"


def ff(args):
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args], check=True)


def prepare_inputs():
    B.mkdir(parents=True, exist_ok=True)
    seg_s = SEG_FRAMES / FPS
    audio = []
    for seg in range(SEGMENTS):
        for st in range(STREAMS):
            path = B / f"a_s{seg:02d}_{st}.ac3"
            if not path.exists():
                ff(["-f", "lavfi", "-i", f"sine=f={200 + 50 * st + 10 * seg}:d={seg_s}",
                    "-c:a", "ac3", "-ac", "2", str(path)])
            audio.append((seg, st, path, seg * seg_s))
    meta = [";FFMETADATA1", "DVD_INTERACTIVE_FORMAT=1.1", "DVD_SOURCE_TITLE=SPIKE_DISC", ""]
    for seg in range(0, SEGMENTS, 3):
        start_ms = int(seg * seg_s * 1000)
        meta += ["[CHAPTER]", "TIMEBASE=1/1000", f"START={start_ms}",
                 f"END={int(start_ms + 3 * seg_s * 1000)}", f"title=Chapter {seg // 3 + 1}", ""]
    (B / "meta.txt").write_text("\n".join(meta), encoding="utf-8")
    (B / "manifest.json").write_text(json.dumps({"format_version": "1.1"}), encoding="utf-8")
    (B / "sector-map.json").write_text(json.dumps({"vmgm/v1c1": [0, 10]}), encoding="utf-8")
    for name in ("overlays.zip", "ifo.zip"):
        with zipfile.ZipFile(B / name, "w", compression=zipfile.ZIP_STORED) as z:
            z.writestr("placeholder.txt", name)
    return audio


def mux(audio):
    out = B / "muxed.mkv"
    args = ["-i", str(OUT / "test.mkv")]
    for seg, st, path, offset in audio:
        args += ["-itsoffset", f"{offset}", "-i", str(path)]
    meta_idx = 1 + len(audio)
    args += ["-f", "ffmetadata", "-i", str(B / "meta.txt")]
    args += ["-map", "0:v"]
    for i in range(len(audio)):
        args += ["-map", f"{i + 1}:a"]
    args += ["-map_metadata", str(meta_idx), "-map_chapters", str(meta_idx), "-c", "copy"]
    for i, (seg, st, _, _) in enumerate(audio):
        args += [f"-metadata:s:a:{i}", f"title=domain{seg:02d}/audio{st}"]
    attachments = [("manifest.json", "application/json"), ("overlays.zip", "application/zip"),
                   ("ifo.zip", "application/zip"), ("sector-map.json", "application/json")]
    for i, (name, mime) in enumerate(attachments):
        args += ["-attach", str(B / name), f"-metadata:s:t:{i}", f"mimetype={mime}",
                 f"-metadata:s:t:{i}", f"filename={name}"]
    args.append(str(out))
    cmd_len = len(subprocess.list2cmdline(["ffmpeg", *args]))
    ff(args)
    print(f"inputs={meta_idx + 1} attachments={len(attachments)} command_chars={cmd_len}")
    return out


def check(out, audio):
    probe = json.loads(subprocess.run(
        ["ffprobe", "-v", "error", "-show_streams", "-show_chapters", "-show_format", "-of", "json",
         str(out)], capture_output=True, text=True, check=True).stdout)
    kinds = [s["codec_type"] for s in probe["streams"]]
    print("streams:", {k: kinds.count(k) for k in set(kinds)})
    print("format tags:", probe["format"].get("tags"))
    print("chapters:", [(c["start_time"], c["tags"]["title"]) for c in probe["chapters"]])
    print("attachments:", [(s["tags"].get("filename"), s["tags"].get("mimetype"))
                           for s in probe["streams"] if s["codec_type"] == "attachment"])
    bad = []
    for i, (seg, st, _, offset) in enumerate(audio):
        first = subprocess.run(
            ["ffprobe", "-v", "error", "-select_streams", f"a:{i}", "-show_entries", "packet=pts_time",
             "-read_intervals", "%+#1", "-of", "csv=p=0", str(out)],
            capture_output=True, text=True, check=True).stdout.split()[0]
        if abs(float(first) - offset) > 0.001:
            bad.append((i, offset, first))
    print(f"audio first-packet offsets: {len(audio) - len(bad)}/{len(audio)} correct; wrong={bad}")


if __name__ == "__main__":
    tracks = prepare_inputs()
    muxed = mux(tracks)
    check(muxed, tracks)
