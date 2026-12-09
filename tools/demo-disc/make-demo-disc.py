#!/usr/bin/env python3
"""Build a small DVD-Video demo disc from a short cut of a free film.

The film is Big Buck Bunny, (c) copyright 2008, Blender Foundation / www.bigbuckbunny.org,
licensed under CC BY 3.0. This script downloads the official 1080p archive from
download.blender.org (pinned by SHA-256) into the output folder, cuts four 15 s scenes,
and makes the disc with ffmpeg, Pillow, spumux and dvdauthor (`brew install dvdauthor`).

The disc has a root menu (Play, Chapters, Audio, Extras), a chapter page with a thumbnail
per scene, an audio page (the film's sound and a 440 Hz test tone), an Extras page, and one
title of 60 s with four chapters. The menus are film frames with text drawn into them; the
highlight is a translucent accent fill and border, so the text under it stays readable.
Menu pictures are composed on a square-pixel 854x480 canvas and then squeezed to the 720x480
stored frame, so the letters are not stretched on a 16:9 display.

Usage: python3 tools/demo-disc/make-demo-disc.py [--out DIR] [--stamp-name NAME]

The output folder (default /private/tmp/interdvd-demo) receives `source/` (the archive and
the film), `work/` (intermediate files) and `disc/VIDEO_TS`. Nothing is written to the
repository by default. `work/` and `disc/` are replaced only if this script made them: the
script leaves a marker file in the output folder, and stops if `work/` or `disc/` exists
without it. The disc's provider name (IFO and BUP) is set to NAME (default BIG BUCK BUNNY).

Steps to take the landing-page pictures (manual; the script does not run them). Run them
from the repository root, after the disc is made:

    # 1. Pack the disc with the CLI (it uses the ffmpeg on PATH, not the bundled one)
    cargo run --release -p dvd-packer-cli -- pack /private/tmp/interdvd-demo/disc/VIDEO_TS \\
        -o /private/tmp/interdvd-demo/demo-disc.mkv --preset fast-hevc-hardware

    # 2. Packer pictures: the installed app, so its bundled ffmpeg is the one shown
    mkdir -p /private/tmp/interdvd-demo/shots /private/tmp/interdvd-demo/settings /private/tmp/interdvd-demo/final
    IDVD_GUI_SETTINGS=/private/tmp/interdvd-demo/settings/packer-gui.json \\
      "/Applications/InterDVD Packer.app/Contents/MacOS/dvd-packer-gui" \\
      --script tools/demo-disc/packer-shots.txt

    # 3. Player pictures and the menu checks: the installed player with a temporary settings file
    IDVD_PLAYER_SETTINGS=/private/tmp/interdvd-demo/settings/player.json \\
      "/Applications/InterDVD Player.app/Contents/MacOS/dvd-player" \\
      /private/tmp/interdvd-demo/demo-disc.mkv --script tools/demo-disc/player-shots.txt \\
      --capture-dir /private/tmp/interdvd-demo/shots --exit-after-script

    # 4. Player captures include the window's 60 px black bars top and bottom (1920x1200 window):
    #    crop the menu capture to 1920x1080 (PIL: crop((0, 60, 1920, 1140))) and save it as
    #    /private/tmp/interdvd-demo/final/player-root-menu.png; save the title capture, which
    #    is whole because its controls reach below the film, as
    #    /private/tmp/interdvd-demo/final/player-title-controls.png.
    # 5. WebP: at most 1600 px wide and 200 KB each. Packer pictures go from
    #    /private/tmp/interdvd-demo/shots/ to /private/tmp/interdvd-demo/final/ the same way.
    cwebp -q 85 -resize 1600 0 /private/tmp/interdvd-demo/final/NAME.png -o site/images/NAME.webp
"""

import argparse
import hashlib
import shutil
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

# DVD frame as stored (anamorphic 16:9 with 720x480 pixels) and the square-pixel canvas the
# menus are drawn on (854x480 is 16:9 with square pixels), so text is not stretched on screen.
W, H = 720, 480
CANVAS_W, CANVAS_H = 854, 480
CHAPTER_SECONDS = 15
DEFAULT_OUT = Path("/private/tmp/interdvd-demo")
DEFAULT_STAMP = "BIG BUCK BUNNY"
OUTPUT_MARKER = ".make-demo-disc-output"

FILM_URL = "https://download.blender.org/demo/movies/BBB/bbb_sunflower_1080p_30fps_normal.mp4.zip"
FILM_SHA256 = "e320fef389ec749117d0c1583945039266a40f25483881c2ff0d33207e62b362"
FILM_MEMBER = "bbb_sunflower_1080p_30fps_normal.mp4"

# Colours from docs/design-guidelines.md (dark look of the apps).
TEXT = (238, 239, 242)
TEXT_MUTED = (176, 180, 188)
ACCENT = (61, 139, 255)

# Font files shipped with macOS; the first style name found is used, else Pillow's default.
TITLE_FONT = ("/System/Library/Fonts/Supplemental/Didot.ttc", ("Regular",))
LABEL_FONT = ("/System/Library/Fonts/Avenir Next.ttc", ("Medium", "Regular"))
LABEL_FONT_SIZE = 26

# Start second (in the film) of each chapter's 15 s scene, in chapter order. Each scene
# keeps the bunny in frame; the chapter thumbnail is the scene's first frame.
CHAPTER_STARTS = [90, 131, 195, 240]

COL_X = 470              # text column (display pixels; title-safe area is x 85..769, y 48..432)
TITLE_Y, KICKER_Y = 150, 92
ROW_TOP = 206           # top of the first text row in the list layout
ROW_STEP = 52
ROW_H = 42
ROW_W = 300
THUMB_W, THUMB_H, THUMB_GAP, THUMB_X, THUMB_TOP = 150, 84, 16, 96, 300

# Each menu page: a film frame (second) and a crop of it (x, y, width, height in the 1920x1080
# frame) to place the subject on the right, the title, the buttons and a note.
# "list" pages stack text rows; "thumbs" pages show one thumbnail per chapter, then Back.
MENUS = [
    {
        "title": "Big Buck Bunny",
        "kicker": "Demo disc",
        "frame": 165,
        "crop": (480, 135, 1440, 810),
        "layout": "list",
        "buttons": [
            ("Play", "g1 = 1; audio = 0; jump title 1;"),
            ("Chapters", "jump menu 2;"),
            ("Audio", "jump menu 3;"),
            ("Extras", "jump menu 4;"),
        ],
    },
    {
        "title": "Chapters",
        "kicker": "Big Buck Bunny",
        "frame": 165,
        "crop": (480, 135, 1440, 810),
        "layout": "thumbs",
        "buttons": [
            ("Chapter 1", "g1 = 1; audio = 0; jump title 1;"),
            ("Chapter 2", "g1 = 2; audio = 0; jump title 1;"),
            ("Chapter 3", "g1 = 3; audio = 0; jump title 1;"),
            ("Chapter 4", "g1 = 4; audio = 0; jump title 1;"),
            ("Back", "jump menu 1;"),
        ],
    },
    {
        "title": "Audio",
        "kicker": "Big Buck Bunny",
        "frame": 195,
        "crop": (480, 135, 1440, 810),
        "layout": "list",
        "note": ["Film sound: the film's own stereo track.", "Test tone: a 440 Hz sine wave."],
        "buttons": [
            ("Film sound", "g1 = 1; audio = 0; jump title 1;"),
            ("Test tone", "g1 = 1; audio = 1; jump title 1;"),
            ("Back", "jump menu 1;"),
        ],
    },
    {
        "title": "Extras",
        "kicker": "Big Buck Bunny",
        "frame": 405,
        "crop": (560, 0, 1360, 450),
        "layout": "list",
        "note": ["No extras on this demo disc."],
        "buttons": [("Back", "jump menu 1;")],
    },
]


def system_font(spec, size):
    """A macOS font face by file and style name; Pillow's bundled font if it is missing."""
    path, styles = spec
    if Path(path).exists():
        for index in range(12):
            try:
                font = ImageFont.truetype(path, size, index=index)
            except (OSError, ValueError):
                break
            if font.getname()[1] in styles:
                return font
    return ImageFont.load_default(size=size)


def shadowed_text(img, xy, text, font, fill, anchor="lm"):
    """Text with a soft dark shadow, so it reads over a bright film frame."""
    mask = Image.new("L", img.size, 0)
    ImageDraw.Draw(mask).text((xy[0], xy[1] + 2), text, font=font, fill=150, anchor=anchor)
    img.paste((0, 0, 0), mask=mask.filter(ImageFilter.GaussianBlur(3)))
    ImageDraw.Draw(img).text(xy, text, font=font, fill=fill, anchor=anchor)


def download_film(out):
    """Fetch the pinned archive (once), check its SHA-256 and extract the film.

    The archive is hashed as it is written, in chunks. The film is extracted under a
    temporary name and renamed only when complete, so an interrupted run never leaves a
    partial film that a later run would take for a good one."""
    film = out / "source" / FILM_MEMBER
    if film.exists():
        return film
    archive = out / "source" / "film.zip"
    archive.parent.mkdir(parents=True, exist_ok=True)
    print(f"downloading {FILM_URL}")
    digest = hashlib.sha256()
    with urllib.request.urlopen(FILM_URL, timeout=120) as resp, open(archive, "wb") as dst:
        for chunk in iter(lambda: resp.read(1 << 20), b""):
            dst.write(chunk)
            digest.update(chunk)
    if digest.hexdigest() != FILM_SHA256:
        archive.unlink()
        sys.exit(f"error: archive SHA-256 is {digest.hexdigest()}, expected {FILM_SHA256}")
    part = film.with_name(FILM_MEMBER + ".part")
    with zipfile.ZipFile(archive) as zf, zf.open(FILM_MEMBER) as src, open(part, "wb") as dst:
        shutil.copyfileobj(src, dst)
    part.replace(film)
    archive.unlink()
    return film


def film_frame(ffmpeg, film, second, out_png):
    """One full-resolution frame (1920x1080) of the film at the given second."""
    run([ffmpeg, "-hide_banner", "-loglevel", "error", "-y", "-ss", str(second), "-i", str(film),
         "-frames:v", "1", str(out_png)])
    return Image.open(out_png).convert("RGB")


def scaled_rect(rect):
    """A display-canvas rectangle (x0, y0, x1, y1) in stored DVD pixels, x1 and y1 exclusive."""
    x0, y0, x1, y1 = rect
    sx, sy = W / CANVAS_W, H / CANVAS_H
    return (round(x0 * sx), round(y0 * sy), round(x1 * sx) - 1, round(y1 * sy) - 1)


def layout_buttons(page):
    """Each button's display rectangle, its label and its thumbnail (chapters only).

    List pages stack rows in the text column. The chapter page puts Back in the column and
    the chapter thumbnails in a row along the bottom."""
    items = []
    last = len(page["buttons"]) - 1
    for i, (label, cmd) in enumerate(page["buttons"]):
        if page["layout"] == "thumbs" and i < last:
            x = THUMB_X + i * (THUMB_W + THUMB_GAP)
            thumb = (x, THUMB_TOP, x + THUMB_W, THUMB_TOP + THUMB_H)
            rect = (x - 6, THUMB_TOP - 6, x + THUMB_W + 6, THUMB_TOP + THUMB_H + 6)
            items.append({"label": label, "cmd": cmd, "rect": rect, "thumb": thumb, "start": CHAPTER_STARTS[i]})
        else:
            top = ROW_TOP + (i if page["layout"] == "list" else 0) * ROW_STEP
            items.append({"label": label, "cmd": cmd, "rect": (COL_X - 18, top, COL_X - 18 + ROW_W, top + ROW_H),
                          "thumb": None, "start": None})
    return items


def draw_menu_background(page, frame, chapter_frames):
    """The film frame with a dark scrim behind the text column, the title, labels, notes
    and chapter thumbnails. The subject of the frame stays on the left."""
    x, y, w, h = page["crop"]
    img = frame.crop((x, y, x + w, y + h)).resize((CANVAS_W, CANVAS_H), Image.LANCZOS)
    scrim = Image.new("L", (CANVAS_W, CANVAS_H), 0)
    sd = ImageDraw.Draw(scrim)
    for column in range(CANVAS_W):
        sd.line([(column, 0), (column, CANVAS_H)], fill=round(235 * min(1.0, max(0.0, (column - 340) / 300))))
    img.paste((8, 10, 14), mask=scrim)
    if page["layout"] == "thumbs":
        img = Image.blend(img, Image.new("RGB", img.size, (8, 10, 14)), 0.25)
    d = ImageDraw.Draw(img)
    shadowed_text(img, (COL_X, KICKER_Y), page["kicker"].upper(), font=system_font(LABEL_FONT, 16),
                  fill=TEXT, anchor="ls")
    shadowed_text(img, (COL_X, TITLE_Y), page["title"], font=system_font(TITLE_FONT, 48),
                  fill=TEXT, anchor="ls")
    label_font = system_font(LABEL_FONT, LABEL_FONT_SIZE)
    for item in layout_buttons(page):
        if item["thumb"]:
            x0, y0, x1, y1 = item["thumb"]
            scene = chapter_frames[item["start"]]
            img.paste(scene.resize((THUMB_W, THUMB_H), Image.LANCZOS), (x0, y0))
            d.rectangle((x0 - 1, y0 - 1, x1, y1), outline=TEXT_MUTED, width=1)
            shadowed_text(img, ((x0 + x1) / 2, y1 + 24), item["label"], font=system_font(LABEL_FONT, 20),
                          fill=TEXT, anchor="mm")
        else:
            x0, y0, x1, y1 = item["rect"]
            shadowed_text(img, (x0 + 18, (y0 + y1) / 2), item["label"], font=label_font, fill=TEXT)
    if page.get("note"):
        last = layout_buttons(page)[-1]["rect"]
        note_font = system_font(LABEL_FONT, 17)
        for n, line in enumerate(page["note"]):
            shadowed_text(img, (COL_X, last[3] + 28 + n * 22), line, font=note_font, fill=TEXT_MUTED)
    shadowed_text(img, (COL_X, 426), "Film: Big Buck Bunny, Blender Foundation, CC BY 3.0",
                  font=system_font(LABEL_FONT, 13), fill=TEXT_MUTED, anchor="ls")
    return img.resize((W, H), Image.LANCZOS)


def button_neighbours(rects):
    """For each button, the nearest button above, below, left and right (spumux names)."""
    def overlap(a0, a1, b0, b1):
        return min(a1, b1) - max(a0, b0)
    out = []
    for i, (x0, y0, x1, y1) in enumerate(rects):
        nav = {}
        for name in ("up", "down", "left", "right"):
            best, best_gap = None, None
            for j, (u0, v0, u1, v1) in enumerate(rects):
                if j == i:
                    continue
                if name == "up" and v1 <= y0 and overlap(x0, x1, u0, u1) > 0:
                    gap = y0 - v1
                elif name == "down" and v0 >= y1 and overlap(x0, x1, u0, u1) > 0:
                    gap = v0 - y1
                elif name == "left" and u1 <= x0 and overlap(y0, y1, v0, v1) > 0:
                    gap = x0 - u1
                elif name == "right" and u0 >= x1 and overlap(y0, y1, v0, v1) > 0:
                    gap = u0 - x1
                else:
                    continue
                if best_gap is None or gap < best_gap:
                    best, best_gap = j, gap
            if best is not None:
                nav[name] = f"b{best + 1}"
        out.append(nav)
    return out


def highlight_pictures(page, work):
    """Highlight and select pictures: transparent, a translucent accent fill, and a border.

    Index 0 is transparent, 1 the border and 2 the fill, so the subpicture has three colours
    and the text under the highlight stays in the menu picture."""
    rects = [scaled_rect(item["rect"]) for item in layout_buttons(page)]
    for name, border, border_alpha, fill, fill_alpha in (
        ("hl.png", ACCENT, 255, ACCENT, 96),
        ("sel.png", TEXT, 255, ACCENT, 200),
    ):
        img = Image.new("P", (W, H), 0)
        img.putpalette([0, 0, 0] + list(border) + list(fill) + [0] * (768 - 9))
        draw = ImageDraw.Draw(img)
        for x0, y0, x1, y1 in rects:
            draw.rectangle((x0, y0, x1, y1), fill=2)
            draw.rectangle((x0, y0, x1, y1), outline=1, width=3)
        img.save(work / name, transparency=bytes([0, border_alpha, fill_alpha]))
    return rects


def write_spumux_xml(page, path, rects):
    """spumux script: one subpicture with the page's buttons and their neighbours."""
    lines = ["<subpictures>", "  <stream>",
             '    <spu start="00:00:00.00" highlight="hl.png" select="sel.png" force="yes">']
    for i, (rect, nav) in enumerate(zip(rects, button_neighbours(rects))):
        attrs = " ".join(f'{name}="{target}"' for name, target in nav.items())
        x0, y0, x1, y1 = rect
        lines.append(f'      <button name="b{i + 1}" x0="{x0}" y0="{y0}" x1="{x1 + 1}" y1="{y1 + 1}" {attrs} />')
    lines += ["    </spu>", "  </stream>", "</subpictures>", ""]
    path.write_text("\n".join(lines))


def write_dvdauthor_xml(path):
    """dvdauthor script: the VMG menus in order, then one title with four chapters."""
    menu_blocks = []
    for n, page in enumerate(MENUS, start=1):
        buttons = "\n".join(f'        <button name="b{i + 1}">{cmd}</button>'
                            for i, (_, cmd) in enumerate(page["buttons"]))
        menu_blocks.append(f'      <pgc>\n        <vob file="menu{n}_sp.mpg" pause="inf"/>\n'
                           f"{buttons}\n      </pgc>")
    starts = ",".join(str(i * CHAPTER_SECONDS) for i in range(len(CHAPTER_STARTS)))
    xml = f"""<dvdauthor dest="disc">
  <vmgm>
    <menus>
      <video format="ntsc" aspect="16:9"/>
{chr(10).join(menu_blocks)}
    </menus>
  </vmgm>
  <titleset>
    <titles>
      <video format="ntsc" aspect="16:9"/>
      <audio format="ac3" channels="2"/>
      <audio format="ac3" channels="2"/>
      <pgc>
        <vob file="title.mpg" chapters="{starts}"/>
        <pre>if (g1 == 2) jump program 2; if (g1 == 3) jump program 3; if (g1 == 4) jump program 4;</pre>
        <post>call vmgm menu 1;</post>
      </pgc>
    </titles>
  </titleset>
</dvdauthor>
"""
    path.write_text(xml)


def run(cmd, **kwargs):
    """Run a tool and stop with its name if it fails."""
    try:
        subprocess.run(cmd, check=True, **kwargs)
    except subprocess.CalledProcessError as err:
        sys.exit(f"error: {cmd[0]} failed with exit code {err.returncode}")


def encode_menu(ffmpeg, picture, out_mpg):
    """A still menu picture as a 10 s NTSC DVD program stream (menus carry no audio)."""
    run([ffmpeg, "-hide_banner", "-loglevel", "error", "-y",
         "-loop", "1", "-framerate", "30", "-t", "10", "-i", str(picture),
         "-an", "-vf", "format=yuv420p,setsar=1",
         "-c:v", "mpeg2video", "-target", "ntsc-dvd", "-aspect", "16:9",
         "-muxdelay", "0", "-muxpreload", "0", str(out_mpg)])


def encode_title(ffmpeg, film, out_mpg):
    """Four 15 s scenes of the film in chapter order, the film's sound, and a test tone."""
    inputs, filters, pads = [], [], ""
    for i, start in enumerate(CHAPTER_STARTS):
        inputs += ["-ss", str(start), "-t", str(CHAPTER_SECONDS), "-i", str(film)]
        filters.append(f"[{i}:v:0]scale={W}:{H},setsar=1,format=yuv420p[v{i}]")
        filters.append(f"[{i}:a:0]aresample=48000[a{i}]")
        pads += f"[v{i}][a{i}]"
    n = len(CHAPTER_STARTS)
    total = CHAPTER_SECONDS * n
    filters.append(f"{pads}concat=n={n}:v=1:a=1[vout][aout]")
    cmd = [ffmpeg, "-hide_banner", "-loglevel", "error", "-y", *inputs,
           "-f", "lavfi", "-t", str(total), "-i", "sine=frequency=440:sample_rate=48000,volume=0.2",
           "-filter_complex", ";".join(filters),
           "-map", "[vout]", "-map", "[aout]", "-map", f"{n}:a",
           "-c:v", "mpeg2video", "-target", "ntsc-dvd", "-aspect", "16:9",
           "-c:a", "ac3", "-b:a", "192k", "-ac", "2", "-muxdelay", "0", "-muxpreload", "0",
           str(out_mpg)]
    run(cmd)


def stamp_disc_name(vts_dir, name):
    """Write the disc's provider name (32 bytes at offset 0x40 of the VMG IFO and BUP).

    dvdauthor writes its own version string there; the packer and players show this field
    as the disc name. Only the name field changes; the rest of each file is left alone."""
    field = name.encode("ascii")[:32].ljust(32, b"\0")
    for file_name in ("VIDEO_TS.IFO", "VIDEO_TS.BUP"):
        path = vts_dir / file_name
        data = bytearray(path.read_bytes())
        data[0x40:0x60] = field
        path.write_bytes(bytes(data))


def clear_previous_run(out):
    """Remove `work/` and `disc/` from an earlier run, but only if this script made them.

    The marker file is written here. A `work/` or `disc/` without it belongs to someone
    else, so the script stops rather than deleting it."""
    out.mkdir(parents=True, exist_ok=True)
    marker = out / OUTPUT_MARKER
    owned = [out / name for name in ("work", "disc") if (out / name).exists()]
    if owned and not marker.exists():
        sys.exit(f"error: {owned[0]} exists and was not made by this script; choose another --out")
    for path in owned:
        shutil.rmtree(path)
    marker.write_text("Written by tools/demo-disc/make-demo-disc.py. Its work/ and disc/ folders are replaced on each run.\n")


def make_chapter_frames(ffmpeg, film, work):
    """Each chapter's first frame at full resolution, cached for the chapter thumbnails."""
    frames = {}
    for start in CHAPTER_STARTS:
        frames[start] = film_frame(ffmpeg, film, start, work / f"scene{start}.png")
    return frames


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT, help="work and output folder")
    parser.add_argument("--stamp-name", default=DEFAULT_STAMP, help="disc name written to the IFO and BUP (ASCII)")
    args = parser.parse_args()
    try:
        args.stamp_name.encode("ascii")
    except UnicodeEncodeError:
        parser.error("--stamp-name must use ASCII characters only")
    for tool in ("ffmpeg", "spumux", "dvdauthor"):
        if shutil.which(tool) is None:
            sys.exit(f"error: {tool} not found on PATH (brew install dvdauthor; ffmpeg from Homebrew)")

    out = args.out.resolve()
    clear_previous_run(out)
    work = out / "work"
    work.mkdir(parents=True, exist_ok=True)
    ffmpeg = shutil.which("ffmpeg")
    film = download_film(out)

    frames = make_chapter_frames(ffmpeg, film, work)
    for n, page in enumerate(MENUS, start=1):
        bg = work / f"menu{n}.png"
        frame = film_frame(ffmpeg, film, page["frame"], work / f"frame{n}.png")
        draw_menu_background(page, frame, frames).save(bg)
        rects = highlight_pictures(page, work)
        raw = work / f"menu{n}.mpg"
        encode_menu(ffmpeg, bg, raw)
        spu_xml = work / f"menu{n}-spu.xml"
        write_spumux_xml(page, spu_xml, rects)
        with open(raw, "rb") as src, open(work / f"menu{n}_sp.mpg", "wb") as dst:
            run(["spumux", "-s0", str(spu_xml)], stdin=src, stdout=dst, cwd=work)

    encode_title(ffmpeg, film, work / "title.mpg")
    write_dvdauthor_xml(work / "dvd.xml")
    run(["dvdauthor", "-o", str(out / "disc"), "-x", str(work / "dvd.xml")], cwd=work)
    stamp_disc_name(out / "disc" / "VIDEO_TS", args.stamp_name)
    print(f"disc written: {out / 'disc' / 'VIDEO_TS'}")


if __name__ == "__main__":
    main()
