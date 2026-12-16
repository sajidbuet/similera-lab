import sys, numpy as np
from PIL import Image
src = r"C:\Research\similera\gui-concept\similera-text.png"
out = r"C:\Research\similera\docs\research\measurements\gui\egui-polish\assets"
im = np.asarray(Image.open(src).convert("RGB")).astype(float)
bg = np.median(im[:60, :60].reshape(-1, 3), axis=0)
print("bg", bg)
navy = np.array([0x14, 0x2b, 0x57], float); blue = np.array([0x62, 0xa5, 0xe6], float)
d = np.linalg.norm(im - bg, axis=2)
mask = d > 25
ys, xs = np.where(mask); y0, y1, x0, x1 = ys.min(), ys.max(), xs.min(), xs.max()
print("bbox", x0, x1, y0, y1)
pad = 6
im = im[y0-pad:y1+pad+1, x0-pad:x1+pad+1]
def make(fg_navy, name, h, blue_out=None):
    # classify each pixel to blue or navy by the nearer reference, then derive alpha from distance to the background along that colour
    dn = np.linalg.norm(im - navy, axis=2); db = np.linalg.norm(im - blue, axis=2)
    isb = db < dn
    ref = np.where(isb[..., None], blue, navy)
    num = np.sum((im - bg) * (ref - bg), axis=2); den = np.sum((ref - bg) ** 2, axis=2)
    a = np.clip(num / den, 0, 1)
    a = np.where(a < 0.04, 0, a)
    col = np.where(isb[..., None], blue if blue_out is None else blue_out, fg_navy)
    rgba = np.dstack([col, a * 255]).astype(np.uint8)
    img = Image.fromarray(rgba, "RGBA")
    w = round(img.width * h / img.height)
    img = img.resize((w, h), Image.LANCZOS)
    img.save(f"{out}\\{name}", optimize=True)
    print(name, img.size)
make(navy, "similera-logo-light.png", 120)   # for light theme (navy wordmark)
make(np.array([238, 244, 252], float), "similera-logo-dark.png", 120, np.array([0x6d, 0xb4, 0xf7], float))  # for dark theme
