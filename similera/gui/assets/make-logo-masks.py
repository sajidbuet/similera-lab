# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Splits the two-colour wordmark bitmaps (navy letters, blue accents; made by make-logo.py / the assets/logo tools) into two white-on-transparent
# masks, "structure" (the navy part) and "accent" (the blue part), so the GUI can tint each with the colours of the active theme.
# Run from this folder:  python make-logo-masks.py
import numpy as np
from PIL import Image

NAVY = np.array([18, 41, 83], float)     # opaque pixels of the *-light.png files (navy wordmark) are this colour
BLUE = np.array([99, 161, 222], float)   # ... and this one (the accent triangles)

def split(src, out_structure, out_accent):
    im = np.asarray(Image.open(src).convert("RGBA")).astype(float)
    rgb, a = im[..., :3], im[..., 3]
    dn = np.linalg.norm(rgb - NAVY, axis=2)
    db = np.linalg.norm(rgb - BLUE, axis=2)
    is_blue = db < dn
    for name, sel in ((out_structure, ~is_blue), (out_accent, is_blue)):
        alpha = np.where(sel, a, 0).astype(np.uint8)
        out = np.dstack([np.full(alpha.shape, 255, np.uint8)] * 3 + [alpha])
        Image.fromarray(out, "RGBA").save(name, optimize=True)
        print(name, out.shape[1], "x", out.shape[0], "opaque px", int((alpha > 0).sum()))

split("similera-wordmark-canvas-light.png", "similera-wordmark-canvas-structure.png", "similera-wordmark-canvas-accent.png")
split("similera-logo-light.png", "similera-logo-structure.png", "similera-logo-accent.png")
