# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
"""Icons of the pre-release programs: the approved icon with a band across its foot that says ALPHA (orange) or BETA (green), so that they are told
apart from the released program on the taskbar, in the Start menu and in Alt+Tab. Colour and word both differ. Up to 40 px the letters are drawn on
the pixel grid; at 16 px there is no room for the word and the band shows the Greek letter. Needs Pillow. Run in gui/assets: python make-alpha-icons.py
The browser edition (similera/web) gets favicon-<stage>.ico and apple-touch-icon-<stage>.png; tools/build-web.ps1 puts them in place of the released ones."""
import struct
from io import BytesIO
from PIL import Image, ImageChops, ImageDraw, ImageFont

STAGES = {"alpha": ("ALPHA", "\u03b1", (200, 80, 0)), "beta": ("BETA", "\u03b2", (0, 122, 82))}
WHITE = (255, 255, 255, 255)
SMALL = {  # 3 x 5
    "A": "010 101 111 101 101", "L": "10 10 10 10 11", "P": "110 101 110 100 100", "H": "101 101 111 101 101",
    "B": "110 101 110 101 110", "E": "111 100 110 100 111", "T": "111 010 010 010 010"}
MEDIUM = {  # 5 x 7, strokes of 2
    "A": "01110 11111 11011 11011 11111 11011 11011", "L": "11000 11000 11000 11000 11000 11111 11111",
    "P": "11110 11111 11011 11111 11110 11000 11000", "H": "11011 11011 11011 11111 11111 11011 11011",
    "B": "11110 11011 11011 11110 11011 11011 11110", "E": "11111 11111 11000 11110 11000 11111 11111",
    "T": "11111 11111 01100 01100 01100 01100 01100"}
GREEK = {"\u03b1": "01101 10011 10010 10011 01101", "\u03b2": "0110 1001 1110 1001 1110 1000"}


def pixel_word(im, word, font, top, k=1):
    """The word centred, its first row at `top`, each font pixel k x k; returns nothing (draws into im)."""
    g = [font[c].split() for c in word]
    w = (sum(len(r[0]) for r in g) + len(g) - 1) * k
    x = (im.width - w + 1) // 2
    for r in g:
        for j, row in enumerate(r):
            for i, b in enumerate(row):
                if b == "1":
                    im.paste(WHITE, (x + i * k, top + j * k, x + (i + 1) * k, top + (j + 1) * k))
        x += (len(r[0]) + 1) * k


def band(im, stage):
    word, greek, colour = STAGES[stage]
    im = im.convert("RGBA")
    n = im.width
    h = {16: 8, 20: 8, 24: 9, 32: 11, 40: 13, 48: 15}.get(n, round(n * 0.30))      # the height of the band, without its white line
    line = max(1, round(n / 48))
    over = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    over.paste(WHITE, (0, n - h - line, n, n - h))
    over.paste(colour + (255,), (0, n - h, n, n))
    if n == 16:
        pixel_word(over, greek, GREEK, n - h + 1)
    elif n in (20, 24):
        pixel_word(over, word, SMALL, n - h + (h - 5) // 2)
    elif n in (32, 40):
        pixel_word(over, word, MEDIUM, n - h + (1 if n == 32 else (h - 7) // 2))
    else:
        k = 8                                                                   # drawn 8 times larger, then reduced
        big = Image.new("L", (n * k, h * k), 0)
        size = 4
        while True:                                                             # the largest letters that fit
            f = ImageFont.truetype("arialbd.ttf", size + 2)
            a, b, c, d = f.getbbox(word)
            if c - a > n * k * 0.86 or d - b > h * k * 0.66:
                break
            size += 2
        f = ImageFont.truetype("arialbd.ttf", size)
        a, b, c, d = f.getbbox(word)
        ImageDraw.Draw(big).text(((n * k - (c - a)) / 2 - a, (h * k - (d - b)) / 2 - b), word, font=f, fill=255)
        over.paste(WHITE, (0, n - h), big.resize((n, h), Image.LANCZOS))
    over.putalpha(ImageChops.multiply(over.getchannel("A"), im.getchannel("A")))  # the rounded corners of the icon
    return Image.alpha_composite(im, over)


def write_ico(path, frames):
    """One PNG entry per size (as assets/logo/tools/build_app_icons.py)."""
    blobs = []
    for im in frames:
        b = BytesIO()
        im.save(b, "PNG", optimize=True)
        blobs.append(b.getvalue())
    off = 6 + 16 * len(frames)
    dirs = b""
    for im, b in zip(frames, blobs):
        w = im.width if im.width < 256 else 0
        dirs += struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(b), off)
        off += len(b)
    with open(path, "wb") as f:
        f.write(struct.pack("<HHH", 0, 1, len(frames)) + dirs + b"".join(blobs))


if __name__ == "__main__":
    for name in ("similera", "similera-lab"):
        ico = Image.open(f"{name}.ico")
        for stage in STAGES:
            out = {s[0]: band(ico.ico.getimage(s), stage) for s in sorted(ico.ico.sizes())}
            write_ico(f"{name}-{stage}.ico", list(out.values()))
            for s in (32, 48, 64):                                              # the window's own icon: Windows asks for 32 px at 100 %, 48 at 150 %, 64 at 200 %
                out[s].save(f"{name}-{stage}-icon-{s}.png", optimize=True)
    web = "../../web"
    ico = Image.open(f"{web}/favicon.ico")
    for stage in STAGES:
        write_ico(f"{web}/favicon-{stage}.ico", [band(ico.ico.getimage(s), stage) for s in sorted(ico.ico.sizes())])
        band(Image.open(f"{web}/apple-touch-icon.png"), stage).save(f"{web}/apple-touch-icon-{stage}.png", optimize=True)
