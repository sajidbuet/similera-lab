# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
#
# make_logo_rom.py -- the built-in logo of logo_breaker.v: reads a 16-colour BMP (as the design's card loader does: 4 bits a pixel, no
# compression, a 40-byte header, at most 320 x 128, rows bottom-up, centred on the 320 x 128 wall) and writes
#   logo_rom.mem  40 960 lines, one hex digit each: the colour index of wall pixel y * 320 + x (0 where the logo does not reach)
#   logo_pal.mem  16 lines, three hex digits each: the palette as 12-bit RGB (the top 4 bits of red, green, blue)
# for $readmemh. Usage (from the sample folder): python tools/make_logo_rom.py sdcard/SIMILERA.BMP
# The two .mem files are the SIMILERA.BMP picture in another form: they carry the picture's licence (LICENSE-ARTWORK.txt).
import struct, sys

def main(path):
    b = open(path, 'rb').read()
    off, = struct.unpack_from('<I', b, 10)
    hsz, w, h = struct.unpack_from('<Iii', b, 14)
    bpp, = struct.unpack_from('<H', b, 28)
    comp, = struct.unpack_from('<I', b, 30)
    if not (bpp == 4 and comp == 0 and hsz == 40 and 0 < w <= 320 and 0 < h <= 128 and off >= 118):
        sys.exit('not a 16-colour BMP of at most 320 x 128 (bottom-up rows): ' + path)
    pal = []
    for i in range(16):
        bl, gr, rd, _ = b[54 + 4 * i: 58 + 4 * i]
        pal.append('%x%x%x' % (rd >> 4, gr >> 4, bl >> 4))
    x0, y0 = (320 - w) >> 1, (127 - h + 1) >> 1
    rowbytes = ((w + 7) >> 3) << 2
    wall = [0] * (320 * 128)
    for r in range(h):
        y = y0 + h - 1 - r
        for x in range(w):
            byte = b[off + r * rowbytes + (x >> 1)]
            wall[y * 320 + x0 + x] = (byte >> 4) if x % 2 == 0 else (byte & 15)
    with open('logo_rom.mem', 'w', newline='\n') as f: f.write(''.join('%x\n' % v for v in wall))
    with open('logo_pal.mem', 'w', newline='\n') as f: f.write(''.join(p + '\n' for p in pal))
    print('logo_rom.mem: %d pixels, %d not colour 0; logo_pal.mem: 16 colours' % (len(wall), sum(1 for v in wall if v)))

if __name__ == '__main__':
    main(sys.argv[1] if len(sys.argv) > 1 else 'sdcard/SIMILERA.BMP')