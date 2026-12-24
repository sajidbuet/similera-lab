# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# (Code. The icon artwork it writes is not under Apache-2.0: see ../README.md.)
#
# The SIMILERA square icon (concept A, "tuned fold", adopted by the author on 2026-12-23): writes the SVGs, PNGs and multi-size .ico
# files of the base, Lab and Web editions, and copies them to every place that uses them (desktop GUI, installer, landing page, web build).
# Geometry and lettering: ../concepts-2026-12/tools/concepts.py (concept_a). 16, 20, 24 px are drawn on the pixel grid there, 32, 40, 48 px
# are the medium layout snapped to whole pixels, 64, 96, 128, 180 and 256 px are rendered from the 256-unit master. Rendering: headless Microsoft Edge (fresh temporary profile, no port).
# Usage: python build_app_icons.py <scratch-dir> [msedge.exe]        (needs Pillow)
import shutil
import struct
import subprocess
import sys
import tempfile
from io import BytesIO
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
LOGO = HERE.parent
ROOT = LOGO.parent.parent
sys.path.insert(0, str(LOGO / "concepts-2026-12" / "tools"))
import concepts as C  # noqa: E402

SCRATCH = Path(sys.argv[1]).resolve()
EDGE = sys.argv[2] if len(sys.argv) > 2 else r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
RENDER = ICO_SIZES + [180]
EDS = {"base": "similera", "lab": "similera-lab", "web": "similera-web"}


CONCEPT = "A"
HINTED = {16, 20, 24, 32, 40, 48}       # sizes with their own pixel-grid SVG; the others use the master


def svg_for(ed, size):
    return C.svg(CONCEPT, size if size in HINTED else 256, ed, "color")


def render():
    SCRATCH.mkdir(parents=True, exist_ok=True)
    tmp = SCRATCH / "svg"
    tmp.mkdir(exist_ok=True)
    imgs, x, y, pos = [], 8, 8, {}
    for ed in EDS:
        x = 8
        for s in RENDER:
            p = tmp / ("%s-%d.svg" % (ed, s))
            p.write_text(svg_for(ed, s), encoding="utf-8")
            imgs.append('<img src="%s" width="%d" height="%d" style="position:absolute;left:%dpx;top:%dpx">' % (p.as_uri(), s, s, x, y))
            pos[(ed, s)] = (x, y)
            x += s + 8
        y += 256 + 8
    html = SCRATCH / "app-icons.html"
    html.write_text("<!doctype html><html><head><style>html,body{margin:0;background:transparent}</style></head><body>%s</body></html>"
                    % "".join(imgs), encoding="utf-8")
    png = SCRATCH / "app-icons.png"
    prof = tempfile.mkdtemp(prefix="edge-prof-", dir=str(SCRATCH))
    try:
        subprocess.run([EDGE, "--headless=new", "--disable-gpu", "--hide-scrollbars", "--disable-extensions", "--no-first-run",
                        "--user-data-dir=" + prof, "--force-device-scale-factor=1", "--default-background-color=00000000",
                        "--window-size=%d,%d" % (x + 8, y + 8), "--screenshot=" + str(png), html.as_uri()],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)
    finally:
        shutil.rmtree(prof, ignore_errors=True)
    im = Image.open(png).convert("RGBA")
    return {k: im.crop((a, b, a + k[1], b + k[1])) for k, (a, b) in pos.items()}


def write_ico(path, frames):
    """ICO with one PNG-compressed entry per size (Windows Vista and later read PNG entries)."""
    blobs = []
    for im in frames:
        b = BytesIO()
        im.save(b, "PNG", optimize=True)
        blobs.append(b.getvalue())
    head = struct.pack("<HHH", 0, 1, len(frames))
    off = 6 + 16 * len(frames)
    dirs = b""
    for im, b in zip(frames, blobs):
        w = im.width if im.width < 256 else 0
        dirs += struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(b), off)
        off += len(b)
    path.write_bytes(head + dirs + b"".join(blobs))


def main():
    shots = render()
    # SVG sources in assets/logo
    for ed, stem in EDS.items():
        (LOGO / ("%s-icon.svg" % stem)).write_text(svg_for(ed, 256), encoding="utf-8")
    (LOGO / "similera-icon-small.svg").write_text(svg_for("base", 32), encoding="utf-8")
    (LOGO / "favicon.svg").write_text(svg_for("base", 16), encoding="utf-8")
    (LOGO / "similera-web-favicon.svg").write_text(svg_for("web", 16), encoding="utf-8")
    # PNGs and ICOs
    for ed, stem in EDS.items():
        for s in ICO_SIZES:
            shots[(ed, s)].save(LOGO / ("%s-icon-%d.png" % (stem, s)), optimize=True)
        shots[(ed, 180)].save(LOGO / ("%s-icon-180.png" % stem), optimize=True)
        write_ico(LOGO / ("%s.ico" % stem), [shots[(ed, s)] for s in ICO_SIZES])
    # consumers
    gui = ROOT / "similera" / "gui" / "assets"
    copies = [(LOGO / "similera.ico", gui / "similera.ico"), (LOGO / "similera-lab.ico", gui / "similera-lab.ico"),
              (LOGO / "similera-icon-64.png", gui / "similera-icon-64.png"),
              (LOGO / "similera-lab-icon-64.png", gui / "similera-lab-icon-64.png"),
              (LOGO / "similera-web-icon-64.png", gui / "similera-web-icon-64.png"),
              (LOGO / "similera-icon-180.png", ROOT / "site" / "brand" / "apple-touch-icon.png"),
              (LOGO / "similera-web.ico", ROOT / "similera" / "web" / "favicon.ico"),
              (LOGO / "similera-web-favicon.svg", ROOT / "similera" / "web" / "favicon.svg"),
              (LOGO / "similera-web-icon-180.png", ROOT / "similera" / "web" / "apple-touch-icon.png")]
    for a, b in copies:
        shutil.copyfile(a, b)
        print("wrote", b.relative_to(ROOT))
    # preview sheet: the three editions at every size, on light and dark
    W = sum(ICO_SIZES) + 12 * (len(ICO_SIZES) + 1)
    sheet = Image.new("RGBA", (W, 2 * 3 * (256 + 12) + 12), (243, 243, 243, 255))
    y = 12
    for bg in ((243, 243, 243), (32, 32, 32)):
        band = Image.new("RGBA", (W, 3 * (256 + 12)), bg + (255,))
        sheet.alpha_composite(band, (0, y - 12))
        for ed in EDS:
            x = 12
            for s in ICO_SIZES:
                sheet.alpha_composite(shots[(ed, s)], (x, y + 256 - s))
                x += s + 12
            y += 256 + 12
    sheet.convert("RGB").save(LOGO / "preview" / "similera-icon-sheet.png", optimize=True)
    print("wrote assets/logo/preview/similera-icon-sheet.png and", len(EDS) * (len(ICO_SIZES) + 1), "PNGs,", len(EDS), "ICOs")


if __name__ == "__main__":
    main()
