"""VobSub palette: does a stream-copied dvd_subtitle track carry the PGC palette into MKV?

Path 1 (direct): stream-copy video + dvd_subtitle from a program stream into MKV.
Path 2 (idx/sub): write the subtitle packets as a .sub program stream plus a generated .idx whose
`palette:` line is the PGC palette from the IFO, then let ffmpeg mux the pair into MKV.
Reference: ffmpeg's dvdsub decoder with -ifo_palette renders the palette-correct image.

Reads the source disc read-only; every output goes to the work dir given on the command line.
Usage: python spike_c_vobsub.py <VIDEO_TS dir> <vts number> <work dir> <start s> <duration s>
"""
import json
import pathlib
import struct
import subprocess
import sys


def pgc_palettes(ifo: pathlib.Path):
    """Return the 16-entry palette (as RGB hex) of every title PGC in a VTS IFO."""
    data = ifo.read_bytes()
    pgcit = struct.unpack(">I", data[0xCC:0xD0])[0] * 2048
    count = struct.unpack(">H", data[pgcit:pgcit + 2])[0]
    palettes = []
    for i in range(count):
        srp = pgcit + 8 + 8 * i
        pgc = pgcit + struct.unpack(">I", data[srp + 4:srp + 8])[0]
        pal = []
        for e in range(16):
            _, y, cr, cb = data[pgc + 0xA4 + 4 * e:pgc + 0xA8 + 4 * e]
            r = y + 1.402 * (cr - 128)
            g = y - 0.344136 * (cb - 128) - 0.714136 * (cr - 128)
            b = y + 1.772 * (cb - 128)
            pal.append("".join(f"{max(0, min(255, round(c))):02x}" for c in (r, g, b)))
        palettes.append(pal)
    return palettes


def ff(*args):
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args], check=True)


def probe_json(*args):
    return json.loads(subprocess.run(["ffprobe", "-v", "error", "-of", "json", *args],
                                     capture_output=True, text=True, check=True).stdout)


def spu_pack_offsets(sub: pathlib.Path):
    """Offsets of packs whose private-stream-1 PES (substream 0x20) carries a PTS (SPU start)."""
    data = sub.read_bytes()
    offsets, pos = [], 0
    while pos + 14 <= len(data):
        if data[pos:pos + 4] != b"\x00\x00\x01\xba":
            pos += 1
            continue
        stuffing = data[pos + 13] & 7
        pes = pos + 14 + stuffing
        if data[pes:pes + 4] == b"\x00\x00\x01\xbb":  # system header in the first pack
            pes += 6 + struct.unpack(">H", data[pes + 4:pes + 6])[0]
        if data[pes:pes + 4] == b"\x00\x00\x01\xbd":
            has_pts = data[pes + 7] & 0x80
            hdr_len = data[pes + 8]
            substream = data[pes + 9 + hdr_len]
            if has_pts and substream == 0x20:
                offsets.append(pos)
        pos += 2048 if len(data) - pos >= 2048 else 14
    return offsets


def main(video_ts, vts, work, start, dur):
    video_ts, work = pathlib.Path(video_ts), pathlib.Path(work)
    work.mkdir(parents=True, exist_ok=True)
    vob = video_ts / f"VTS_{int(vts):02d}_1.VOB"
    ifo = video_ts / f"VTS_{int(vts):02d}_0.IFO"
    palette = pgc_palettes(ifo)[0]
    print("PGC1 palette (RGB):", ",".join(palette))

    cut = ["-fflags", "+genpts", "-probesize", "100M", "-analyzeduration", "100M", "-ss", start, "-i", str(vob), "-t", dur]
    direct = work / "direct.mkv"
    ff(*cut, "-map", "0:v", "-map", "0:s:0", "-c", "copy", str(direct))
    sub = work / "subs.sub"
    ff(*cut, "-map", "0:s:0", "-c", "copy", "-f", "vob", str(sub))

    w, h = (probe_json("-show_streams", "-select_streams", "v", str(direct))["streams"][0][k]
            for k in ("width", "height"))
    mkv_first = float(probe_json("-show_packets", "-select_streams", "s", str(direct))
                      ["packets"][0]["pts_time"])
    sub_pts = [float(p["pts_time"]) for p in probe_json("-show_packets", str(sub))["packets"]]
    # The vob muxer adds its own preload; shift so the .sub timeline matches the video's.
    times = [t - sub_pts[0] + mkv_first for t in sub_pts]
    offsets = spu_pack_offsets(sub)
    print(f"subtitle packets: sub-file PES with PTS={len(sub_pts)} SPU pack starts={len(offsets)}")
    assert len(times) == len(offsets)
    lines = ["# VobSub index file, v7 (do not modify this line!)", f"size: {w}x{h}",
             "palette: " + ", ".join(palette), "langidx: 0", "id: en, index: 0"]
    for t, off in zip(times, offsets):
        ms = round(t * 1000)
        lines.append(f"timestamp: {ms // 3600000:02d}:{ms // 60000 % 60:02d}:{ms // 1000 % 60:02d}:"
                     f"{ms % 1000:03d}, filepos: {off:09x}")
    idx = work / "subs.idx"
    idx.write_text("\n".join(lines) + "\n", encoding="ascii")

    withpal = work / "withpal.mkv"
    ff("-i", str(direct), "-i", str(idx), "-map", "0:v", "-map", "1:s", "-c", "copy", str(withpal))
    for f in (direct, withpal):
        ex = work / f"{f.stem}_extracted"
        subprocess.run(["mkvextract", str(f), "tracks", f"1:{ex}"], capture_output=True, check=True)
        head = [ln for ln in (ex.with_suffix(".idx")).read_text(errors="replace").splitlines()
                if ln.startswith(("size", "palette"))]
        print(f"{f.name}: CodecPrivate -> {head or 'no size/palette lines'}")


if __name__ == "__main__":
    main(*sys.argv[1:6])
