# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Traces the approved SIMILERA wordmark (similera-text.png, the author's artwork) into clean SVG paths.
# Method: 4x bicubic upscale, threshold at the mid level between ink and background, contour extraction,
# Douglas-Peucker to find corners, corner refinement by line intersection, cubic Bezier fitting (Schneider)
# for the curved runs. Output: wordmark-paths.json (path data in the PNG's pixel coordinates).
# Usage: python trace_wordmark.py <similera-text.png> <out.json>
import json
import sys

import cv2
import numpy as np

SRC, OUT = sys.argv[1], sys.argv[2]
UP = 4

im = cv2.imread(SRC)
gray = cv2.cvtColor(im, cv2.COLOR_BGR2GRAY)
hsv = cv2.cvtColor(im, cv2.COLOR_BGR2HSV)
H, W = gray.shape
up = cv2.resize(gray, None, fx=UP, fy=UP, interpolation=cv2.INTER_CUBIC)
up = cv2.GaussianBlur(up, (0, 0), 1.2)
hsv_up = cv2.resize(hsv, None, fx=UP, fy=UP, interpolation=cv2.INTER_CUBIC)

navy_gray = float(np.median(gray[gray < 100]))
bg_gray = float(np.median(gray[:50, :50]))
NAVY_THR = (navy_gray + bg_gray) / 2          # edge between navy and background
blue_mask_small = (hsv[:, :, 0] > 95) & (hsv[:, :, 0] < 115) & (hsv[:, :, 1] > 110) & (hsv[:, :, 2] > 150)
blue_gray = float(np.median(gray[blue_mask_small]))
BLUE_THR = (blue_gray + bg_gray) / 2


def dense_contours(mask):
    cs, hier = cv2.findContours(mask.astype(np.uint8), cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    out = []
    for c in cs:
        if len(c) < 60:
            continue
        p = c[:, 0, :].astype(float)
        out.append(((p + 0.5) / UP))  # to PNG pixel coordinates (edge position)
    return out


def turn_angle(a, b, c):
    v1, v2 = b - a, c - b
    n1, n2 = np.linalg.norm(v1), np.linalg.norm(v2)
    if n1 < 1e-9 or n2 < 1e-9:
        return 0.0
    cosang = np.clip(np.dot(v1, v2) / (n1 * n2), -1, 1)
    return float(np.degrees(np.arccos(cosang)))


# ---- Schneider cubic Bezier fitting -------------------------------------------------
def bez(ctrl, t):
    mt = 1 - t
    return (mt ** 3)[:, None] * ctrl[0] + (3 * mt ** 2 * t)[:, None] * ctrl[1] + (3 * mt * t ** 2)[:, None] * ctrl[2] + (t ** 3)[:, None] * ctrl[3]


def bez_d1(ctrl, t):
    mt = 1 - t
    return (3 * mt ** 2)[:, None] * (ctrl[1] - ctrl[0]) + (6 * mt * t)[:, None] * (ctrl[2] - ctrl[1]) + (3 * t ** 2)[:, None] * (ctrl[3] - ctrl[2])


def bez_d2(ctrl, t):
    mt = 1 - t
    return (6 * mt)[:, None] * (ctrl[2] - 2 * ctrl[1] + ctrl[0]) + (6 * t)[:, None] * (ctrl[3] - 2 * ctrl[2] + ctrl[1])


def chord_param(pts):
    d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(pts, axis=0), axis=1))]
    return d / d[-1]


def gen_bezier(pts, u, t1, t2):
    p0, p3 = pts[0], pts[-1]
    A1 = (3 * (1 - u) ** 2 * u)[:, None] * t1
    A2 = (3 * (1 - u) * u ** 2)[:, None] * t2
    C = np.array([[np.sum(A1 * A1), np.sum(A1 * A2)], [np.sum(A1 * A2), np.sum(A2 * A2)]])
    base = ((1 - u) ** 3)[:, None] * p0 + (3 * (1 - u) ** 2 * u)[:, None] * p0 + (3 * (1 - u) * u ** 2)[:, None] * p3 + (u ** 3)[:, None] * p3
    tmp = pts - base
    X = np.array([np.sum(A1 * tmp), np.sum(A2 * tmp)])
    det = C[0, 0] * C[1, 1] - C[0, 1] * C[1, 0]
    seg = np.linalg.norm(p3 - p0)
    if abs(det) > 1e-12:
        a1 = (X[0] * C[1, 1] - X[1] * C[0, 1]) / det
        a2 = (C[0, 0] * X[1] - C[1, 0] * X[0]) / det
    else:
        a1 = a2 = seg / 3
    if a1 < 1e-6 * seg or a2 < 1e-6 * seg:
        a1 = a2 = seg / 3
    return np.array([p0, p0 + t1 * a1, p3 + t2 * a2, p3])


def reparam(ctrl, pts, u):
    d = bez(ctrl, u) - pts
    d1, d2 = bez_d1(ctrl, u), bez_d2(ctrl, u)
    num = np.sum(d * d1, axis=1)
    den = np.sum(d1 * d1, axis=1) + np.sum(d * d2, axis=1)
    den[np.abs(den) < 1e-12] = 1e-12
    return np.clip(u - num / den, 0, 1)


def fit_cubic(pts, t1, t2, tol, out):
    if len(pts) == 2:
        s = np.linalg.norm(pts[1] - pts[0]) / 3
        out.append(np.array([pts[0], pts[0] + t1 * s, pts[1] + t2 * s, pts[1]]))
        return
    u = chord_param(pts)
    ctrl = gen_bezier(pts, u, t1, t2)
    for _ in range(6):
        err = np.sum((bez(ctrl, u) - pts) ** 2, axis=1)
        if err.max() < tol * tol:
            out.append(ctrl)
            return
        u = reparam(ctrl, pts, u)
        ctrl = gen_bezier(pts, u, t1, t2)
    err = np.sum((bez(ctrl, u) - pts) ** 2, axis=1)
    if err.max() < tol * tol:
        out.append(ctrl)
        return
    split = int(np.argmax(err))
    split = min(max(split, 1), len(pts) - 2)
    tc = pts[split - 1] - pts[split + 1]
    tc = tc / (np.linalg.norm(tc) + 1e-12)
    fit_cubic(pts[:split + 1], t1, tc, tol, out)
    fit_cubic(pts[split:], -tc, t2, tol, out)


def unit(v):
    n = np.linalg.norm(v)
    return v / n if n > 1e-12 else v


def end_tangents(pts, k=10):
    k = min(k, len(pts) - 1)
    return unit(pts[k] - pts[0]), unit(pts[-1 - k] - pts[-1])


# ---- contour to path ----------------------------------------------------------------
def contour_to_path(P, eps=1.5, tol=0.55):
    n = len(P)
    # Douglas-Peucker on the closed contour
    approx = cv2.approxPolyDP(P.astype(np.float32).reshape(-1, 1, 2), eps, True)[:, 0, :]
    # indices of DP vertices in P
    idx = [int(np.argmin(np.sum((P - v) ** 2, axis=1))) for v in approx]
    idx = sorted(set(idx))
    # merge vertex pairs closer than 4 px (a corner blurred by anti-aliasing shows up as two close vertices)
    merged = True
    while merged and len(idx) > 4:
        merged = False
        for k in range(len(idx)):
            k2 = (k + 1) % len(idx)
            if np.linalg.norm(P[idx[k]] - P[idx[k2]]) < 4.0:
                keep = [j for j in range(len(idx)) if j not in (k, k2)]
                new_idx = (idx[k] + idx[k2]) // 2 if idx[k2] > idx[k] else idx[k]
                idx = sorted([idx[j] for j in keep] + [new_idx])
                merged = True
                break
    m = len(idx)
    V = P[idx]
    # polygon-like contour (every dense point within 1.8 px of the polygon): emit refined vertices only
    poly = V.astype(np.float32).reshape(-1, 1, 2)
    far = max(abs(cv2.pointPolygonTest(poly, (float(p[0]), float(p[1])), True)) for p in P[::3])
    edge_len = [np.linalg.norm(V[(i + 1) % m] - V[i]) for i in range(m)]
    if far <= 1.8 and 3 <= m <= 14 and min(edge_len) >= 12:
        lines = []
        for i in range(m):
            a, b = idx[i], idx[(i + 1) % m]
            seg = P[a:b + 1] if b > a else np.vstack([P[a:], P[:b + 1]])
            t = seg[5:-5] if len(seg) > 20 else seg
            vx, vy, x0, y0 = cv2.fitLine(t.astype(np.float32), cv2.DIST_L2, 0, 0.01, 0.01).ravel()
            lines.append((np.array([x0, y0]), np.array([vx, vy])))
        verts = []
        for i in range(m):
            (p1, d1), (p2, d2) = lines[i - 1], lines[i]
            M = np.array([d1, -d2]).T
            q = V[i]
            if abs(np.linalg.det(M)) > 0.17:
                tt = np.linalg.solve(M, p2 - p1)
                cand = p1 + d1 * tt[0]
                if np.linalg.norm(cand - V[i]) < 4.0:
                    q = cand
            verts.append(q)
        return "M" + "L".join("%.2f %.2f" % tuple(q) for q in verts) + "Z"
    corner = []
    for i in range(m):
        a, b, c = V[i - 1], V[i], V[(i + 1) % m]
        ang = turn_angle(a, b, c)
        l1, l2 = np.linalg.norm(b - a), np.linalg.norm(c - b)
        corner.append((ang >= 28 and min(l1, l2) >= 10) or ang >= 70)
    ci = [i for i in range(m) if corner[i]]
    segs = []  # list of (kind, dense points)
    if not ci:
        # smooth closed contour: split in two halves
        ci = [0, m // 2]
    for j, i0 in enumerate(ci):
        i1 = ci[(j + 1) % len(ci)]
        a, b = idx[i0], idx[i1]
        pts = P[a:b + 1] if b > a else np.vstack([P[a:], P[:b + 1]])
        interior = (i1 - i0 - 1) % m
        ch = pts[-1] - pts[0]
        nrm = np.linalg.norm(ch)
        if nrm > 1e-6:
            tp = pts[8:-8] if len(pts) > 24 else pts
            devs = np.abs(ch[0] * (tp[:, 1] - pts[0, 1]) - ch[1] * (tp[:, 0] - pts[0, 0])) / nrm
            is_straight = bool(devs.max() < 1.0)
        else:
            is_straight = False
        segs.append((is_straight, pts, i0, i1))
    # refine corner positions by line intersection when both neighbours are straight
    cpos = {}
    for j, i0 in enumerate(ci):
        prev = segs[j - 1]
        nxt = segs[j]
        if prev[0] and nxt[0] and len(prev[1]) > 40 and len(nxt[1]) > 40:
            def line(pts):
                t = pts[6:-6] if len(pts) > 24 else pts
                vx, vy, x0, y0 = cv2.fitLine(t.astype(np.float32), cv2.DIST_L2, 0, 0.01, 0.01).ravel()
                return np.array([x0, y0]), np.array([vx, vy])
            (p1, d1), (p2, d2) = line(prev[1]), line(nxt[1])
            M = np.array([d1, -d2]).T
            if abs(np.linalg.det(M)) > 0.2:
                t = np.linalg.solve(M, p2 - p1)
                q = p1 + d1 * t[0]
                if np.linalg.norm(q - V[i0]) < 3.0:
                    cpos[i0] = q
    def cp(i0):
        return cpos.get(i0, V[i0])
    d = []
    start = cp(ci[0])
    d.append("M%.2f %.2f" % tuple(start))
    for j, (straight, pts, i0, i1) in enumerate(segs):
        p0, p3 = cp(i0), cp(i1)
        if straight:
            d.append("L%.2f %.2f" % tuple(p3))
            continue
        # smooth the interior along the contour (anti-aliasing jitter), keep the end points
        k = 12
        ker = np.exp(-0.5 * (np.arange(-3 * k // 2, 3 * k // 2 + 1) / (k / 2.0)) ** 2)
        ker /= ker.sum()
        padn = len(ker) // 2
        padded = np.vstack([pts[:1].repeat(padn, axis=0), pts, pts[-1:].repeat(padn, axis=0)])
        sm = np.stack([np.convolve(padded[:, c], ker, mode="valid") for c in range(2)], axis=1)
        pts = sm
        pts[0], pts[-1] = p0, p3
        t1, t2 = end_tangents(pts)
        out = []
        fit_cubic(pts, t1, t2, tol, out)
        for c in out:
            chord = unit(c[3] - c[0])
            dev = max(abs(chord[0] * (c[1] - c[0])[1] - chord[1] * (c[1] - c[0])[0]), abs(chord[0] * (c[2] - c[0])[1] - chord[1] * (c[2] - c[0])[0]))
            if dev < 0.12:
                d.append("L%.2f %.2f" % tuple(c[3]))
            else:
                d.append("C%.2f %.2f %.2f %.2f %.2f %.2f" % (*c[1], *c[2], *c[3]))
    d.append("Z")
    return "".join(d)


def trace(mask, **kw):
    return " ".join(contour_to_path(P, **kw) for P in dense_contours(mask))


# letters: navy ink only (gray below the navy/background midpoint). Left-to-right connected components of the 1x mask.
navy_small = gray < NAVY_THR
n, lab, st, _ = cv2.connectedComponentsWithStats(navy_small.astype(np.uint8), connectivity=8)
comps = sorted([i for i in range(1, n) if st[i, 4] > 200], key=lambda i: st[i, 0])
names = ["S", "I1", "M", "I2", "L", "E", "R", "A"]
result = {"size": [W, H], "bg_gray": bg_gray, "navy_gray": navy_gray, "letters": {}, "blue": {}}
for nm, ci_ in zip(names, comps):
    x, y, w, h = st[ci_][:4]
    x0, y0, x1, y1 = max(x - 6, 0), max(y - 6, 0), min(x + w + 6, W), min(y + h + 6, H)
    # navy mask at UP scale restricted to this letter's window
    win = np.zeros_like(up, dtype=bool)
    win[y0 * UP:y1 * UP, x0 * UP:x1 * UP] = True
    mask = (up < NAVY_THR) & win
    # keep only the component that belongs to this letter (other letters are excluded by the window, except neighbours' fringes)
    cnt, labu, stu, _ = cv2.connectedComponentsWithStats(mask.astype(np.uint8), connectivity=8)
    keep = [i for i in range(1, cnt) if stu[i, 4] > 20000]
    m2 = np.isin(labu, keep)
    result["letters"][nm] = {"bbox": [int(x), int(y), int(w), int(h)], "d": trace(m2)}
# blue shapes: connected components of the blue mask
nb, labb, stb, _ = cv2.connectedComponentsWithStats(blue_mask_small.astype(np.uint8), connectivity=8)
bnames = {}
for i in range(1, nb):
    if stb[i, 4] > 80:
        x, y, w, h, a = stb[i]
        bnames["blue@%d,%d" % (x, y)] = (int(x), int(y), int(w), int(h))
for key, (x, y, w, h) in bnames.items():
    x0, y0, x1, y1 = max(x - 5, 0), max(y - 5, 0), min(x + w + 5, W), min(y + h + 5, H)
    win = np.zeros_like(up, dtype=bool)
    win[y0 * UP:y1 * UP, x0 * UP:x1 * UP] = True
    hh, ss, vv = hsv_up[:, :, 0], hsv_up[:, :, 1], hsv_up[:, :, 2]
    bm = (hh > 92) & (hh < 118) & (ss > 70) & (vv > 140) & win
    # polygons: DP only, tight
    cs, _ = cv2.findContours(bm.astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    cbig = max(cs, key=cv2.contourArea)
    hull = cv2.convexHull(cbig)
    ap = cv2.approxPolyDP(hull, 6.0, True)[:, 0, :].astype(float)
    ap = (ap + 0.5) / UP
    result["blue"][key] = {"bbox": [x, y, w, h], "pts": [[round(float(a), 2), round(float(b), 2)] for a, b in ap]}
result["colors"] = {
    "navy_rgb": [int(v) for v in np.median(im[gray < 100], axis=0)[::-1]],
    "blue_rgb": [int(v) for v in np.median(im[blue_mask_small], axis=0)[::-1]],
    "bg_rgb": [int(v) for v in np.median(im[:50, :50].reshape(-1, 3), axis=0)[::-1]],
}
json.dump(result, open(OUT, "w"), indent=1)
print("letters:", {k: (v["bbox"], len(v["d"])) for k, v in result["letters"].items()})
print("blue:", {k: v["pts"] for k, v in result["blue"].items()})
print(result["colors"])



