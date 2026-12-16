# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Report 69: make a 16-colour (4 bits a pixel) Windows BMP of a logo for the logo-breaker fixture's microSD card.
# usage: python make_bmp.py <in.png> <out.bmp> [--w 320] [--h 128] [--bg ECF0F6] [--crop x0,y0,x1,y1] [--preview out.png]
# The picture is scaled to fit inside the W x H canvas with a 6-pixel margin, centred on the background colour, and reduced to 16 colours
# (index 0 = the background). BMP layout: BITMAPFILEHEADER (14 bytes) + BITMAPINFOHEADER (40) + 16 palette entries (B, G, R, 0) = 118 bytes
# of header, then the rows bottom-up, each W/2 bytes (W a multiple of 8, so no padding), the left pixel in the high nibble.
import argparse, struct
from PIL import Image

def main():
    a = argparse.ArgumentParser()
    a.add_argument("src"); a.add_argument("dst")
    a.add_argument("--w", type=int, default=320); a.add_argument("--h", type=int, default=128)
    a.add_argument("--bg", default="ECF0F6"); a.add_argument("--crop"); a.add_argument("--preview")
    o = a.parse_args()
    assert o.w % 8 == 0, "width must be a multiple of 8"
    bg = tuple(int(o.bg[i:i + 2], 16) for i in (0, 2, 4))
    im = Image.open(o.src).convert("RGBA")
    if o.crop: im = im.crop(tuple(int(v) for v in o.crop.split(",")))
    flat = Image.new("RGBA", im.size, bg + (255,)); flat.alpha_composite(im); im = flat.convert("RGB")
    s = min((o.w - 12) / im.width, (o.h - 12) / im.height)
    im = im.resize((max(1, round(im.width * s)), max(1, round(im.height * s))), Image.LANCZOS)
    canvas = Image.new("RGB", (o.w, o.h), bg); canvas.paste(im, ((o.w - im.width) // 2, (o.h - im.height) // 2))
    q = canvas.quantize(colors=16, method=Image.MEDIANCUT, dither=Image.Dither.NONE)
    pal = q.getpalette()[:48]; pal += [0] * (48 - len(pal))
    cols = [tuple(pal[3 * i:3 * i + 3]) for i in range(16)]
    px = list(q.getdata())
    # index 0 = the colour nearest the background (the game scores bricks that are not background)
    b = min(range(16), key=lambda i: sum((cols[i][k] - bg[k]) ** 2 for k in range(3)))
    order = [b] + [i for i in range(16) if i != b]; inv = {old: new for new, old in enumerate(order)}
    cols = [cols[i] for i in order]; px = [inv[p] for p in px]
    rows = []
    for y in range(o.h - 1, -1, -1):
        r = px[y * o.w:(y + 1) * o.w]
        rows.append(bytes((r[x] << 4) | r[x + 1] for x in range(0, o.w, 2)))
    data = b"".join(rows)
    off = 14 + 40 + 64
    head = struct.pack("<2sIHHI", b"BM", off + len(data), 0, 0, off)
    info = struct.pack("<IiiHHIIiiII", 40, o.w, o.h, 1, 4, 0, len(data), 2835, 2835, 16, 16)
    palb = b"".join(bytes((c[2], c[1], c[0], 0)) for c in cols)
    open(o.dst, "wb").write(head + info + palb + data)
    print(f"{o.dst}: {o.w}x{o.h}, 4 bits, {off + len(data)} bytes, background index 0 = #{cols[0][0]:02X}{cols[0][1]:02X}{cols[0][2]:02X}")
    if o.preview:
        pv = Image.new("P", (o.w, o.h)); pv.putpalette([v for c in cols for v in c]); pv.putdata(px)
        pv.convert("RGB").resize((o.w * 2, o.h * 2), Image.NEAREST).save(o.preview)

if __name__ == "__main__":
    main()
