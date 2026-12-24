# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Turns the static emblem SVG into a compact Rust scene for the egui app: every element becomes a flattened polyline, a polygon or a rounded rectangle
# with its CSS class names, in the emblem's local coordinates (the app maps them onto the wordmark canvas). egui cannot play SVG, so the app
# repaints this scene every frame with colours taken from a timeline that mirrors the animated SVG (docs: assets/logo/README.md).
# Usage: python gen_scene.py ../similera-emblem.svg <out logo_scene.rs>
import math
import re
import sys
import xml.etree.ElementTree as ET

src, out = sys.argv[1], sys.argv[2]
NS = "{http://www.w3.org/2000/svg}"


def tokens(d):
    for m in re.finditer(r"([MLHVAQZCS])|(-?\d+(?:\.\d+)?)", d):
        yield m.group(1) or float(m.group(2))


def arc_pts(x0, y0, rx, ry, large, sweep, x1, y1, n=12):
    # SVG endpoint arc (no rotation) -> centre parametrisation
    dx, dy = (x0 - x1) / 2, (y0 - y1) / 2
    lam = (dx / rx) ** 2 + (dy / ry) ** 2
    if lam > 1:
        rx *= math.sqrt(lam)
        ry *= math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * dy * dy - ry * ry * dx * dx
    den = rx * rx * dy * dy + ry * ry * dx * dx
    co = math.sqrt(max(0, num / den)) * (-1 if large == sweep else 1)
    cxp, cyp = co * rx * dy / ry, -co * ry * dx / rx
    cx, cy = cxp + (x0 + x1) / 2, cyp + (y0 + y1) / 2
    a0 = math.atan2((dy - cyp) / ry, (dx - cxp) / rx)
    a1 = math.atan2((-dy - cyp) / ry, (-dx - cxp) / rx)
    da = a1 - a0
    if sweep and da < 0:
        da += 2 * math.pi
    if not sweep and da > 0:
        da -= 2 * math.pi
    return [(cx + rx * math.cos(a0 + da * i / n), cy + ry * math.sin(a0 + da * i / n)) for i in range(1, n + 1)]


def flatten(d):
    """Returns a list of subpaths: (points, closed)."""
    tk = list(tokens(d))
    i = 0
    subs, cur, closed = [], [], False
    x = y = 0.0
    cmd = None
    lastc = None
    while i < len(tk):
        if isinstance(tk[i], str):
            cmd = tk[i]
            i += 1
        if cmd == "M":
            if cur:
                subs.append((cur, closed))
            x, y = tk[i], tk[i + 1]
            i += 2
            cur, closed = [(x, y)], False
            cmd = "L"
        elif cmd == "L":
            x, y = tk[i], tk[i + 1]
            i += 2
            cur.append((x, y))
        elif cmd == "H":
            x = tk[i]
            i += 1
            cur.append((x, y))
        elif cmd == "V":
            y = tk[i]
            i += 1
            cur.append((x, y))
        elif cmd == "A":
            rx, ry, _rot, large, sweep, ex, ey = tk[i:i + 7]
            i += 7
            cur += arc_pts(x, y, rx, ry, int(large), int(sweep), ex, ey)
            x, y = ex, ey
        elif cmd == "Q":
            cx, cy, ex, ey = tk[i:i + 4]
            i += 4
            for k in range(1, 11):
                t = k / 10
                cur.append(((1 - t) ** 2 * x + 2 * (1 - t) * t * cx + t * t * ex, (1 - t) ** 2 * y + 2 * (1 - t) * t * cy + t * t * ey))
            x, y = ex, ey
        elif cmd in ("C", "S"):
            if cmd == "C":
                c1x, c1y, c2x, c2y, ex, ey = tk[i:i + 6]
                i += 6
            else:
                c2x, c2y, ex, ey = tk[i:i + 4]
                i += 4
                c1x, c1y = (2 * x - lastc[0], 2 * y - lastc[1]) if lastc else (x, y)
            for k in range(1, 13):
                t = k / 12
                u = 1 - t
                cur.append((u**3 * x + 3 * u * u * t * c1x + 3 * u * t * t * c2x + t**3 * ex, u**3 * y + 3 * u * u * t * c1y + 3 * u * t * t * c2y + t**3 * ey))
            x, y = ex, ey
            lastc = (c2x, c2y)
            continue
        elif cmd == "Z":
            closed = True
            subs.append((cur, True))
            cur, closed = [], False
            cmd = None
        else:
            raise SystemExit("unsupported path command %r" % cmd)
    if cur:
        subs.append((cur, closed))
    return subs


els = []   # (kind, cls, grp, pts, extra)


def add(kind, cls, grp, pts, extra=(0, 0, 0, 0)):
    els.append((kind, cls, grp, [(round(a, 2), round(b, 2)) for a, b in pts], extra))


def walk(node, grp):
    for ch in node:
        tag = ch.tag.replace(NS, "")
        cls = ch.get("class", "")
        if tag == "g":
            walk(ch, cls)
            continue
        if tag == "rect":
            x, y, w, h = (float(ch.get(k)) for k in ("x", "y", "width", "height"))
            add(0, cls, grp, [(x, y), (x + w, y + h)], (float(ch.get("rx", 0)), 0, 0, 0))
        elif tag == "polygon":
            pts = [tuple(float(v) for v in p.split(",")) for p in ch.get("points").split()]
            add(1, cls, grp, pts)
        elif tag == "path":
            subs = flatten(ch.get("d"))
            if "nv" == cls and len(subs) == 2:
                # the L: outline with the channel cut out. egui fills only convex polygons, so split the outline into two and
                # draw the channel afterwards as a thick stroke in the background colour (kind 2, class "hole").
                p = subs[0][0]
                add(1, "nv", grp, [p[0], p[1], p[2], (p[2][0], p[6][1]), p[6]])
                add(1, "nv", grp, [p[3], p[4], p[5], (p[2][0], p[5][1])])
                continue
            if "pl" in cls.split():
                add(2, cls, grp, subs[0][0], (float(ch.get("pathLength", 0)), 0, 0, 0))
                if "pl-ch" in cls.split():
                    add(2, "hole", grp, subs[0][0])
                continue
            for pts, closed in subs:
                if "ah" in cls.split() or "rt-head" in cls.split():
                    add(1, cls, grp, pts)
                else:
                    add(3 if closed else 2, cls, grp, pts)
        elif tag == "ellipse":
            cx, cy, rx, ry = (float(ch.get(k)) for k in ("cx", "cy", "rx", "ry"))
            add(3, cls, grp, [(cx + rx * math.cos(2 * math.pi * k / 24), cy + ry * math.sin(2 * math.pi * k / 24)) for k in range(24)])
        elif tag in ("title", "desc", "style"):
            pass
        else:
            raise SystemExit("unsupported element " + tag)


# the transform of a glyph path (translate) is applied here
root = ET.parse(src).getroot()
emb = [g for g in root.iter(NS + "g") if g.get("class") == "emb"][0]


def apply_translate(el):
    for ch in el.iter():
        tr = ch.get("transform")
        if tr and tr.startswith("translate("):
            tx, ty = (float(v) for v in re.findall(r"-?\d+(?:\.\d+)?", tr))
            d = ch.get("d")
            def shift(m):
                return m.group(0)
            # shift absolute coordinates: M/L/H/V/A/Q tokens in order
            tk = list(tokens(d))
            outp, cmd, k, idx = [], None, 0, 0
            parts = []
            while k < len(tk):
                if isinstance(tk[k], str):
                    cmd = tk[k]
                    parts.append(cmd)
                    k += 1
                    if cmd == "Z":
                        cmd = None
                    continue
                if cmd in ("M", "L"):
                    parts += [tk[k] + tx, tk[k + 1] + ty]
                    k += 2
                elif cmd == "H":
                    parts.append(tk[k] + tx)
                    k += 1
                elif cmd == "V":
                    parts.append(tk[k] + ty)
                    k += 1
                elif cmd == "A":
                    a = tk[k:k + 7]
                    parts += [a[0], a[1], a[2], a[3], a[4], a[5] + tx, a[6] + ty]
                    k += 7
                elif cmd == "Q" or cmd == "S":
                    a = tk[k:k + 4]
                    parts += [a[0] + tx, a[1] + ty, a[2] + tx, a[3] + ty]
                    k += 4
                elif cmd == "C":
                    a = tk[k:k + 6]
                    parts += [a[0] + tx, a[1] + ty, a[2] + tx, a[3] + ty, a[4] + tx, a[5] + ty]
                    k += 6
            ch.set("d", " ".join(str(v) for v in parts))
            del ch.attrib["transform"]


apply_translate(emb)
walk(emb, "")
# draw the channel (hole) right after the L polygons, not at the end with the pulses
h = [e for e in els if e[1] == "hole"][0]
els.remove(h)
last_l = max(i for i, e in enumerate(els) if e[1] == "nv" and e[0] == 1 and e[2] == "")
els.insert(last_l + 1, h)

def fl(v):
    s = "%g" % v
    return s if ("." in s or "e" in s) else s + ".0"


with open(out, "w", encoding="utf-8") as f:
    f.write("// Copyright (c) 2026 Sajid Muhaimin Choudhury.\n")
    f.write("// GENERATED by assets/logo/tools/gen_scene.py from assets/logo/similera-emblem.svg: do not edit by hand.\n")
    f.write("// kind: 0 rounded rect (pts = top-left, bottom-right; e0 = radius), 1 convex polygon (fill), 2 open polyline, 3 closed polyline, pulses carry the path length in e0.\n")
    f.write("pub struct El { pub kind: u8, pub cls: &'static str, pub grp: &'static str, pub e0: f32, pub pts: &'static [[f32; 2]] }\n")
    f.write("pub static SCENE: &[El] = &[\n")
    for kind, cls, grp, pts, extra in els:
        ps = ",".join("[%s,%s]" % (fl(a), fl(b)) for a, b in pts)
        f.write('    El { kind: %d, cls: "%s", grp: "%s", e0: %s, pts: &[%s] },\n' % (kind, cls, grp, fl(extra[0]), ps))
    f.write("];\n")
print(len(els), "elements")
