# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
#
# S-01 (docs/small-updates.md): the Lab edition's icon = the SIMILERA icon with the word "Lab" in yellow, dark-outlined, in the lower right.
# Reads  similera.ico (16/32/48/64/128/256) and similera-icon-64.png (the window icon),
# writes similera-lab.ico (same sizes) and similera-lab-icon-64.png.
# The letters are drawn here from simple shapes (no font file is used), so the result is the same on every PC:
# a hand-made pixel bitmap for 16 and 32 px (crisp at the sizes Windows uses in lists and the taskbar), filled shapes drawn
# 8x larger and scaled down for 48 px and up.
# Run from this folder:  python make-lab-icon.py      (needs Pillow and numpy)
from PIL import Image, ImageDraw, ImageFilter

YELLOW = (255, 214, 10, 255)    # #FFD60A: reads on the icon's navy and on its light-grey "L"
OUTLINE = (8, 16, 40, 255)      # darker than the icon's navy, so the letters stay apart from what lies under them

# "Lab" as a 13 x 7 bitmap: L (3 wide), gap, a (4), gap, b (4)
BITMAP = [
    "X........X...",
    "X........X...",
    "X....XX..XXX.",
    "X......X.X..X",
    "X....XXX.X..X",
    "X...X..X.X..X",
    "XXX..XXX.XXX.",
]


def bitmap_mask(scale):
    w, h = len(BITMAP[0]), len(BITMAP)
    m = Image.new("L", (w * scale, h * scale), 0)
    d = ImageDraw.Draw(m)
    for y, row in enumerate(BITMAP):
        for x, c in enumerate(row):
            if c == "X":
                d.rectangle([x * scale, y * scale, (x + 1) * scale - 1, (y + 1) * scale - 1], fill=255)
    return m


def vector_mask(cap):
    """The letters at cap height `cap` pixels (drawn 8x larger, then scaled down)."""
    k = 8
    H = cap * k
    sw = 0.24 * H                       # stroke width
    xh = 0.70 * H                       # x-height of a and b
    bw = 0.78 * H                       # bowl width of a and b
    gap = 0.14 * H
    lw = 0.56 * H                       # width of L
    W = lw + gap + bw + gap + bw
    pad = int(0.02 * H) + 1
    m = Image.new("L", (int(W) + 2 * pad, int(H) + 2 * pad), 0)
    d = ImageDraw.Draw(m)
    o = pad
    # L
    d.rectangle([o, o, o + sw, o + H], fill=255)
    d.rectangle([o, o + H - sw, o + lw, o + H], fill=255)
    # a: a ring and a full-height flat stem on its right (so it is not read as "o")
    x0 = o + lw + gap
    ring = [x0, o + H - xh, x0 + bw - sw * 0.4, o + H]
    d.ellipse(ring, fill=255)
    d.ellipse([ring[0] + sw, ring[1] + sw, ring[2] - sw, ring[3] - sw], fill=0)
    d.rectangle([x0 + bw - sw, o + H - xh, x0 + bw, o + H], fill=255)
    # b: a full-height stem on the left and a ring
    x1 = x0 + bw + gap
    ring = [x1 + sw * 0.4, o + H - xh, x1 + bw, o + H]
    d.ellipse(ring, fill=255)
    d.ellipse([ring[0] + sw, ring[1] + sw, ring[2] - sw, ring[3] - sw], fill=0)
    d.rectangle([x1, o, x1 + sw, o + H], fill=255)
    return m.resize((m.width // k, m.height // k), Image.LANCZOS)


def badge(icon):
    """Draws "Lab" in the lower right of `icon` (RGBA, square) and returns the new image."""
    s = icon.width
    if s <= 16:
        mask, out = bitmap_mask(1), 1
    elif s <= 32:
        mask, out = bitmap_mask(2), 1
    else:
        mask, out = vector_mask(round(0.28 * s)), max(2, round(s / 40))
    # outline = the mask grown by `out` pixels (on a canvas `out` pixels larger on every side)
    padded = Image.new("L", (mask.width + 2 * out, mask.height + 2 * out), 0)
    padded.paste(mask, (out, out))
    mask = padded
    grown = mask.copy()
    for _ in range(out):
        grown = grown.filter(ImageFilter.MaxFilter(3))
    grown = Image.eval(grown, lambda v: 255 if v > 24 else v * 10)
    # 16 and 32 px: flush to the lower-right corner (every pixel counts); larger: inside the rounded corner
    margin = 0 if s <= 32 else round(0.05 * s)
    off = (s - grown.width - margin, s - grown.height - margin)
    res = icon.copy()
    dark = Image.new("RGBA", grown.size, OUTLINE)
    res.alpha_composite(Image.composite(dark, Image.new("RGBA", grown.size, (0, 0, 0, 0)), grown), off)
    yel = Image.new("RGBA", mask.size, YELLOW)
    res.alpha_composite(Image.composite(yel, Image.new("RGBA", mask.size, (0, 0, 0, 0)), mask), off)
    return res


def main():
    ico = Image.open("similera.ico")
    sizes = sorted(ico.info["sizes"])
    frames = []
    for sz in sizes:
        ico.size = sz
        ico.load()
        frames.append(badge(ico.convert("RGBA").copy()))
    big = frames[-1]
    big.save("similera-lab.ico", format="ICO", sizes=sizes, append_images=frames[:-1])
    badge(Image.open("similera-icon-64.png").convert("RGBA")).save("similera-lab-icon-64.png", optimize=True)
    print("wrote similera-lab.ico", sizes, "and similera-lab-icon-64.png")


if __name__ == "__main__":
    main()
