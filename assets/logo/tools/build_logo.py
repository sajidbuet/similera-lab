# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Builds the SIMILERA logo SVGs: static emblem, full logo (emblem + traced wordmark), animated full logo, dark variants, demo page.
# The emblem is authored here as SVG fragments (geometry in emblem coordinates, 1570 x 392); the wordmark paths come from
# trace_wordmark.py (the author's approved wordmark, similera-text.png). Colours are CSS custom properties so that themes can override them.
# Usage: python build_logo.py <wordmark-paths.json> <out-dir>
import json
import math
import sys

WM = json.load(open(sys.argv[1]))
OUT = sys.argv[2]

NAVY, BLUE = "#122953", "#63A1DE"
LIGHT = dict(navy="#122953", blue="#63A1DE", surf="#ECF0F6", tile="#A5BCD9", alt="#AFC6E4", pulse="#EAF3FF", mesh="#122953")
DARK = dict(navy="#EEF4FC", blue="#6DB4F7", surf="#0D1A33", tile="#5679AC", alt="#7C96BB", pulse="#FFFFFF", mesh="#EEF4FC")


def f(v):
    s = "%.2f" % v
    return s.rstrip("0").rstrip(".") if "." in s else s


def rpath(pts, r=14):
    """Polyline with rounded corners (radius r, reduced on short legs)."""
    d = "M%s %s" % (f(pts[0][0]), f(pts[0][1]))
    for i in range(1, len(pts) - 1):
        p0, p1, p2 = pts[i - 1], pts[i], pts[i + 1]
        v1 = (p0[0] - p1[0], p0[1] - p1[1])
        v2 = (p2[0] - p1[0], p2[1] - p1[1])
        l1, l2 = math.hypot(*v1), math.hypot(*v2)
        rr = min(r, l1 / 2, l2 / 2)
        a = (p1[0] + v1[0] / l1 * rr, p1[1] + v1[1] / l1 * rr)
        b = (p1[0] + v2[0] / l2 * rr, p1[1] + v2[1] / l2 * rr)
        cross = v1[0] * v2[1] - v1[1] * v2[0]
        sweep = 0 if cross > 0 else 1
        d += "L%s %sA%s %s 0 0 %d %s %s" % (f(a[0]), f(a[1]), f(rr), f(rr), sweep, f(b[0]), f(b[1]))
    d += "L%s %s" % (f(pts[-1][0]), f(pts[-1][1]))
    return d


# ------------------------------------------------------------------ emblem geometry (local coordinates)
GATE_X, GATE_W, GATE_H = 0, 196, 96
GATE_CY = [76, 196, 316]
ENTRY_Y = [100, 196, 292]
SH = 60                                # shift of the L group to the right (aligns the emblem's L over the wordmark's L)
LX0, LX1 = 540 + SH, 650 + SH            # upright
FOOT_X1, FOOT_Y0, FOOT_Y1 = 944 + SH, 300, 380
TOP = 12
CHAMF_DX, CHAMF_DY = 44, 40
COLS = [782 - 66 + 0, 782, 846, 912]  # mesh vertical lines x (716, 782, 846, 912)
COLS = [716 + SH, 782 + SH, 846 + SH, 912 + SH]
ROWS = [22, 86, 144, 202, 266]         # mesh horizontal lines y
TILE_X = [728 + SH, 792 + SH, 856 + SH]
TILE_Y = [36, 94, 152, 210]
TILE_W, TILE_H = 42, 42
SEL_Y = 144
FSM_CY = 170
NODE_W, NODE_H = 96, 92
NODE_X = [1100, 1248, 1396]
NODE_Y0, NODE_Y1 = FSM_CY - NODE_H // 2, FSM_CY + NODE_H // 2

# --- L: navy outline + channel cut-out (evenodd) + blue fold + inset tile
l_outer = "M%d %dL%d %dH%dV%dH%dV%dH%dZ" % (LX0, TOP + CHAMF_DY, LX0 + CHAMF_DX, TOP, LX1, FOOT_Y0, FOOT_X1, FOOT_Y1, LX0)
CH_X, CH_W = 595 + SH, 22
CH_R = 56
CH_Y_END, CH_X_END = 340, 880 + SH
ch_top = 62
cy0 = CH_Y_END - CH_R
l_hole = ("M%d %dV%dA%d %d 0 0 0 %d %dH%dV%dH%dA%d %d 0 0 1 %d %dV%dZ" % (
    CH_X - CH_W // 2, ch_top, cy0, CH_R + CH_W // 2, CH_R + CH_W // 2, CH_X + CH_R, CH_Y_END + CH_W // 2, CH_X_END,
    CH_Y_END - CH_W // 2, CH_X + CH_R, CH_R - CH_W // 2, CH_R - CH_W // 2, CH_X + CH_W // 2, cy0, ch_top))
channel_center = "M%d %dV%dA%d %d 0 0 0 %d %dH%d" % (CH_X, ch_top, cy0, CH_R, CH_R, CH_X + CH_R, CH_Y_END, CH_X_END)
fold = "%d,%d %d,%d %d,%d" % (650 + SH, 236, 620 + SH, 300, 704 + SH, 300)
inset = (896 + SH, 323, 34, 34)

# --- gates (modules 196x96, symbol drawn with strokes)
def gate_symbol(kind, cy):
    # local origin at module left, vertical centre cy; symbol body x 56..118
    x0 = GATE_X
    parts = []
    def P(d, cls="gs"):
        parts.append('<path class="%s" d="%s"/>' % (cls, d))
    t = cy
    if kind == "and":
        P("M%d %dH%dA26 26 0 0 1 %d %dH%dZ" % (x0 + 62, t - 26, x0 + 92, x0 + 92, t + 26, x0 + 62))
        P("M%d %dH%d" % (x0 + 28, t - 13, x0 + 62))
        P("M%d %dH%d" % (x0 + 28, t + 13, x0 + 62))
        P("M%d %dH%d" % (x0 + 118, t, GATE_W))
    else:
        shift = 12 if kind == "xor" else 0
        bx = x0 + 52 + shift
        P("M%d %dQ%d %d %d %dQ%d %d %d %dQ%d %d %d %dZ" % (bx, t - 26, bx + 40, t - 26, bx + 70, t, bx + 40, t + 26, bx, t + 26, bx + 18, t, bx, t - 26))
        if kind == "xor":
            P("M%d %dQ%d %d %d %d" % (x0 + 52, t - 26, x0 + 70, t, x0 + 52, t + 26))
        P("M%d %dH%d" % (x0 + 28, t - 12, x0 + 59))
        P("M%d %dH%d" % (x0 + 28, t + 12, x0 + 59))
        P("M%d %dH%d" % (bx + 70, t, GATE_W))
    return "".join(parts)


gates = []
for kind, cy in zip(("and", "or", "xor"), GATE_CY):
    gates.append('<g class="g-%s"><rect class="nv" x="%d" y="%d" width="%d" height="%d" rx="18"/>%s</g>' % (kind, GATE_X, cy - GATE_H // 2, GATE_W, GATE_H, gate_symbol(kind, cy)))

# --- left traces (gate output -> terminal at the L's left edge)
def trace_pts(cy, ey):
    if cy == ey:
        return [(GATE_W, cy), (LX0 - 8, ey)]
    return [(GATE_W, cy), (360, cy), (360, ey), (LX0 - 8, ey)]


left_traces = []
for kind, cy, ey in zip(("and", "or", "xor"), GATE_CY, ENTRY_Y):
    left_traces.append('<path class="tr tr-%s" d="%s"/>' % (kind, rpath(trace_pts(cy, ey), 14)))
    left_traces.append('<rect class="nv term term-%s" x="%d" y="%d" width="14" height="14"/>' % (kind, LX0 - 20, ey - 7))
or_trace_d = rpath(trace_pts(GATE_CY[1], ENTRY_Y[1]), 14)

# --- fabric
tiles = []
for r, ty in enumerate(TILE_Y):
    for c, tx in enumerate(TILE_X):
        tiles.append('<rect class="tile t-%d-%d" x="%d" y="%d" width="%d" height="%d" rx="6"/>' % (r, c, tx, ty, TILE_W, TILE_H))
mesh = []
for x in COLS:
    mesh.append("M%d %dV%d" % (x, ROWS[0], ROWS[-1]))
for y in ROWS:
    mesh.append("M%d %dH%d" % (COLS[0], y, COLS[-1]))
mesh_d = "".join(mesh)
# stubs from the L's right edge into the mesh
stubs_d = "".join("M%d %dH%d" % (LX1 - 2, y, COLS[0]) for y in (ROWS[1], ROWS[3]))
# selected route pieces
OUT_X = 956 + SH
rt_a = "M%d %dH%d" % (LX1 - 2, SEL_Y, COLS[1])
rt_mid = "M%d %dH%d" % (COLS[1], SEL_Y, COLS[2])
rt_b_pts = [(COLS[2], SEL_Y), (OUT_X, SEL_Y), (OUT_X, FSM_CY), (NODE_X[0] - 12, FSM_CY)]
rt_b = rpath(rt_b_pts, 14)
alt1 = "M%d %dV%dH%dV%d" % (COLS[1], SEL_Y, ROWS[3], COLS[2], SEL_Y)
alt2 = "M%d %dV%dH%dV%d" % (COLS[1], SEL_Y, ROWS[1], COLS[2], SEL_Y)
rt_full_pts = [(LX1 - 2, SEL_Y), (OUT_X, SEL_Y), (OUT_X, FSM_CY), (NODE_X[0] - 12, FSM_CY)]
rt_full = rpath(rt_full_pts, 14)
switch_nodes = [(COLS[0], ROWS[1]), (COLS[0], ROWS[2]), (COLS[0], ROWS[3]), (COLS[1], ROWS[1]), (COLS[1], ROWS[2]), (COLS[1], ROWS[3]),
                (COLS[2], ROWS[1]), (COLS[2], ROWS[2]), (COLS[2], ROWS[3]), (COLS[3], ROWS[2]), (COLS[3], ROWS[0]), (COLS[3], ROWS[1]),
                (COLS[3], ROWS[3]), (COLS[3], ROWS[4]), (COLS[1], ROWS[0]), (COLS[2], ROWS[0])]
switches = "".join('<rect class="sw%s" x="%s" y="%s" width="13" height="13" rx="2"/>' % (
    " sw-a" if (x, y) == (COLS[1], ROWS[2]) else (" sw-c" if (x, y) == (COLS[2], ROWS[2]) else ""), f(x - 6.5), f(y - 6.5)) for x, y in switch_nodes)

# --- state machine
def glyph(ch, cx, cy):
    # geometric glyphs in a 40 x 56 box, centre (cx, cy), stroked
    ox, oy = cx - 20, cy - 28
    shapes = {
        "S": "M34 8H18C10 8 6 13 6 19S10 30 18 30H26C34 30 38 35 38 41S34 52 26 52H6",
        "0": None,
        "1": "M9 19L22 8V52",
        "2": "M7 19C7 12 12 8 20 8S34 12 34 20C34 28 27 33 7 52H37",
    }
    if ch == "0":
        return '<ellipse class="gl" cx="%s" cy="%s" rx="13" ry="21"/>' % (f(cx), f(cy))
    return '<path class="gl" transform="translate(%s %s)" d="%s"/>' % (f(ox), f(oy), shapes[ch])


fsm_nodes = []
for i, x in enumerate(NODE_X):
    cx = x + NODE_W // 2
    fsm_nodes.append('<g class="st st%d"><rect class="stb" x="%d" y="%d" width="%d" height="%d" rx="20"/>%s%s</g>' % (
        i, x, NODE_Y0, NODE_W, NODE_H, glyph("S", cx - 20, FSM_CY), glyph(str(i), cx + 22, FSM_CY)))


def arrow_right(x0, x1, y):
    return '<path class="al" d="M%d %dH%d"/><path class="ah" d="M%d %dL%d %dL%d %dZ"/>' % (x0, y, x1 - 8, x1, y, x1 - 14, y - 9, x1 - 14, y + 9)


ar01 = '<g class="ar ar01">%s</g>' % arrow_right(NODE_X[0] + NODE_W + 8, NODE_X[1] - 6, FSM_CY)
ar12 = '<g class="ar ar12">%s</g>' % arrow_right(NODE_X[1] + NODE_W + 8, NODE_X[2] - 6, FSM_CY)
cx0, cx2 = NODE_X[0] + NODE_W // 2, NODE_X[2] + NODE_W // 2
back_y = NODE_Y1 + 40
back_line = "M%d %dV%dA18 18 0 0 1 %d %dH%dA18 18 0 0 1 %d %dV%d" % (cx2, NODE_Y1 + 2, back_y - 18, cx2 - 18, back_y, cx0 + 18, cx0, back_y - 18, NODE_Y1 + 18)
back = '<g class="ar arb"><path class="al" d="%s"/><path class="ah" d="M%d %dL%d %dL%d %dZ"/></g>' % (
    back_line, cx0, NODE_Y1 + 4, cx0 - 9, NODE_Y1 + 19, cx0 + 9, NODE_Y1 + 19)
skip_y = NODE_Y0 - 40
skip_line = "M%d %dV%dA18 18 0 0 1 %d %dH%dA18 18 0 0 1 %d %dV%d" % (cx0, NODE_Y0 - 2, skip_y + 18, cx0 + 18, skip_y, cx2 - 18, cx2, skip_y + 18, NODE_Y0 - 18)
skip = '<g class="ar ars"><path class="al" d="%s"/><path class="ah" d="M%d %dL%d %dL%d %dZ"/></g>' % (
    skip_line, cx2, NODE_Y0 - 4, cx2 - 9, NODE_Y0 - 19, cx2 + 9, NODE_Y0 - 19)

# secondary traces framing the diagram (connected to the fabric's right edge)
sec = []
sec_defs = [
    ([(COLS[3], ROWS[0]), (1470, ROWS[0])], True),
    ([(COLS[3], ROWS[1]), (968 + SH, ROWS[1]), (968 + SH, 46), (1430, 46)], True),
    ([(COLS[3], ROWS[3]), (1004 + SH, ROWS[3]), (1004 + SH, 296), (1430, 296)], True),
    ([(COLS[3], ROWS[4]), (968 + SH, ROWS[4]), (968 + SH, 330), (1470, 330)], True),
]
for pts, tail in sec_defs:
    sec.append('<path class="tr2" d="%s"/>' % rpath(pts, 14))
    ex, ey = pts[-1]
    sec.append('<rect class="tsq" x="%d" y="%d" width="14" height="14"/>' % (ex + 8, ey - 7))
    sec.append('<path class="tdash" d="M%d %dH%d"/>' % (ex + 32, ey, ex + 32 + 40))
    sec.append('<path class="tdash2" d="M%d %dH%d"/>' % (ex + 82, ey, ex + 82 + 10))

pulses = (
    '<path class="pl pl-in" pathLength="1000" d="%s"/>' % or_trace_d
    + '<path class="pl pl-ch" pathLength="1000" d="%s"/>' % channel_center
    + '<path class="pl pl-rt" pathLength="1000" d="%s"/>' % rt_full
    + '<path class="pl pl-alt" pathLength="1000" d="%s"/>' % ("M%d %dH%dV%dH%dV%dH%d" % (LX1 - 2, SEL_Y, COLS[1], ROWS[3], COLS[2], SEL_Y, OUT_X))
)

emblem_body = (
    '<g class="emb">'
    + "".join(gates)
    + "".join(left_traces)
    + '<path class="nv" fill-rule="evenodd" d="%s%s"/>' % (l_outer, l_hole)
    + '<polygon class="bl fold" points="%s"/>' % fold
    + '<rect class="bl inset" x="%d" y="%d" width="%d" height="%d"/>' % inset
    + "".join(tiles)
    + '<path class="mesh" d="%s"/>' % mesh_d
    + '<path class="stub" d="%s"/>' % stubs_d
    + '<path class="alt alt2" d="%s"/>' % alt2
    + '<path class="alt alt1" d="%s"/>' % alt1
    + '<path class="rt rt-a" d="%s"/>' % rt_a
    + '<path class="rt rt-mid" d="%s"/>' % rt_mid
    + '<path class="rt rt-b" d="%s"/>' % rt_b
    + '<path class="rt-head" d="M%d %dL%d %dL%d %dZ"/>' % (NODE_X[0] - 4, FSM_CY, NODE_X[0] - 18, FSM_CY - 10, NODE_X[0] - 18, FSM_CY + 10)
    + switches
    + "".join(sec)
    + skip + back + ar01 + ar12
    + "".join(fsm_nodes)
    + pulses
    + "</g>"
)

# ------------------------------------------------------------------ wordmark
wm = []
for nm, v in WM["letters"].items():
    wm.append('<path d="%s"/>' % v["d"])
wm_navy = '<g class="nv wm" fill-rule="evenodd">%s</g>' % "".join(wm)
wm_blue = '<g class="bl wm">%s</g>' % "".join('<polygon points="%s"/>' % " ".join("%s,%s" % (f(p[0]), f(p[1])) for p in v["pts"]) for v in WM["blue"].values())
# the traced L has the same inset tile and fold as blue shapes (found as blue components): all three are in WM["blue"]

# ------------------------------------------------------------------ animation timeline
T = 11.6
ON, OFF = BLUE, "var(--sl-navy)"
kfs = []
rules = []


def kf(name, steps, base):
    """steps: list of (t, {prop: value}); base: {prop: value} at 0 and T."""
    pts = [(0.0, dict(base))] + steps + [(T, dict(base))]
    out = ["@keyframes %s{" % name]
    for t, props in pts:
        out.append("%s%%{%s}" % (f(t / T * 100), ";".join("%s:%s" % (k, v) for k, v in props.items())))
    out.append("}")
    kfs.append("".join(out))


def apply(sel, name, ease="ease-in-out"):
    rules.append(".sl-play %s{animation:%s %ss %s 1 both}" % (sel, name, f(T), ease))


# state cards: fill
def card_track(i, on_ranges):
    # on_ranges: list of (t_on_start, t_on_end) when active, with 0.2 s fades
    steps = []
    initial_on = (i == 0)
    state = initial_on
    for a, b in on_ranges:
        pass
    return steps


S0_ON = BLUE
cards = {
    0: [(0.0, ON), (3.4, ON), (3.6, OFF), (5.2 + 0.35, OFF), (5.2 + 0.55, ON), (8.6, ON), (8.8, OFF), (9.5 + 0.35, OFF), (9.5 + 0.55, ON), (T, ON)],
    1: [(0.0, OFF), (3.4 + 0.35, OFF), (3.4 + 0.55, ON), (4.3, ON), (4.5, OFF), (T, OFF)],
    2: [(0.0, OFF), (4.3 + 0.35, OFF), (4.3 + 0.55, ON), (5.2, ON), (5.4, OFF), (8.6 + 0.35, OFF), (8.6 + 0.55, ON), (9.5, ON), (9.7, OFF), (T, OFF)],
}
# S0 also "captures" the input at 2.9 (brief lighter blue)
cards[0] = [(0.0, ON), (2.85, ON), (3.0, "#A9CEF3"), (3.25, ON)] + [x for x in cards[0] if x[0] >= 3.4]
for i, seq in cards.items():
    base_v = ON if i == 0 else OFF
    kf("k-st%d" % i, [(t, {"fill": v}) for t, v in seq if 0 < t < T], {"fill": base_v})
    rules.append(".sl-play .st%d .stb{animation:k-st%d %ss linear 1 both}" % (i, i, f(T)))

# arrows (colour via currentColor): lit while the transition happens
def arrow_track(name, t0, base_col, lit="var(--sl-blue)", extra=None):
    kf(name, [(t0 - 0.1, {"color": base_col}), (t0 + 0.1, {"color": lit}), (t0 + 0.75, {"color": lit}), (t0 + 0.95, {"color": base_col})], {"color": base_col})


arrow_track("k-ar01", 3.4, "var(--sl-navy)")
arrow_track("k-ar12", 4.3, "var(--sl-navy)")
kf("k-arb", [(5.1, {"color": "var(--sl-navy)"}), (5.3, {"color": "var(--sl-blue)"}), (5.95, {"color": "var(--sl-blue)"}), (6.15, {"color": "var(--sl-navy)"}),
             (9.4, {"color": "var(--sl-navy)"}), (9.6, {"color": "var(--sl-blue)"}), (10.25, {"color": "var(--sl-blue)"}), (10.45, {"color": "var(--sl-navy)"})], {"color": "var(--sl-navy)"})
kf("k-ars", [(8.5, {"color": "var(--sl-alt)"}), (8.7, {"color": "var(--sl-blue)"}), (9.35, {"color": "var(--sl-blue)"}), (9.55, {"color": "var(--sl-alt)"})], {"color": "var(--sl-alt)"})
for nm, k in (("ar01", "k-ar01"), ("ar12", "k-ar12"), ("arb", "k-arb"), ("ars", "k-ars")):
    rules.append(".sl-play .%s{animation:%s %ss linear 1 both}" % (nm, k, f(T)))

# tiles: configuration sweep 6.2 .. 7.5, diagonal wave
for r in range(4):
    for c in range(3):
        t0 = 6.3 + 0.13 * (r + c)
        kf("k-t%d%d" % (r, c), [(t0, {"fill": "var(--sl-tile)"}), (t0 + 0.2, {"fill": "#8FBCEB"}), (t0 + 0.55, {"fill": "var(--sl-tile)"})], {"fill": "var(--sl-tile)"})
        rules.append(".sl-play .t-%d-%d{animation:k-t%d%d %ss linear 1 both}" % (r, c, r, c, f(T)))

# reroute: the middle segment dims, the alternate lights; back at the end
kf("k-rtmid", [(7.65, {"stroke": "var(--sl-blue)"}), (7.9, {"stroke": "var(--sl-alt)"}), (10.75, {"stroke": "var(--sl-alt)"}), (11.0, {"stroke": "var(--sl-blue)"})], {"stroke": "var(--sl-blue)"})
rules.append(".sl-play .rt-mid{animation:k-rtmid %ss linear 1 both}" % f(T))
kf("k-alt1", [(7.75, {"stroke": "var(--sl-alt)"}), (8.0, {"stroke": "var(--sl-blue)"}), (10.75, {"stroke": "var(--sl-blue)"}), (11.0, {"stroke": "var(--sl-alt)"})], {"stroke": "var(--sl-alt)"})
rules.append(".sl-play .alt1{animation:k-alt1 %ss linear 1 both}" % f(T))
# the two shared switch points flash when the route changes
for nm in ("sw-a", "sw-c"):
    kf("k-" + nm, [(7.5, {"fill": "var(--sl-surf)"}), (7.7, {"fill": "var(--sl-blue)"}), (8.2, {"fill": "var(--sl-blue)"}), (8.5, {"fill": "var(--sl-surf)"}),
                   (10.7, {"fill": "var(--sl-surf)"}), (10.85, {"fill": "var(--sl-blue)"}), (11.2, {"fill": "var(--sl-surf)"})], {"fill": "var(--sl-surf)"})
    rules.append(".sl-play .%s{animation:k-%s %ss linear 1 both}" % (nm, nm, f(T)))

# gate flash and the terminal of the OR input
kf("k-gor", [(0.2, {"stroke": "var(--sl-surf)"}), (0.45, {"stroke": "var(--sl-blue)"}), (0.95, {"stroke": "var(--sl-blue)"}), (1.2, {"stroke": "var(--sl-surf)"})], {"stroke": "var(--sl-surf)"})
rules.append(".sl-play .g-or .gs{animation:k-gor %ss linear 1 both}" % f(T))
kf("k-termor", [(0.9, {"fill": "var(--sl-navy)"}), (1.05, {"fill": "var(--sl-blue)"}), (1.6, {"fill": "var(--sl-blue)"}), (1.8, {"fill": "var(--sl-navy)"})], {"fill": "var(--sl-navy)"})
rules.append(".sl-play .term-or{animation:k-termor %ss linear 1 both}" % f(T))


def pulse(name, sel, t0, t1):
    kf(name, [(t0 - 0.001, {"opacity": "0", "stroke-dashoffset": "120"}), (t0, {"opacity": "1", "stroke-dashoffset": "120"}),
              (t1, {"opacity": "1", "stroke-dashoffset": "-1000"}), (t1 + 0.001, {"opacity": "0", "stroke-dashoffset": "-1000"})],
       {"opacity": "0", "stroke-dashoffset": "120"})
    rules.append(".sl-play %s{animation:%s %ss linear 1 both}" % (sel, name, f(T)))


pulse("k-pin", ".pl-in", 0.35, 1.0)
pulse("k-pch", ".pl-ch", 1.0, 1.9)
pulse("k-prt", ".pl-rt", 1.9, 2.95)
pulse("k-palt", ".pl-alt", 7.95, 8.5)

# clock marker blink on the S0 card edge is not used (keeps the emblem calm)

REDUCED = "@media (prefers-reduced-motion:reduce){.sl-play *{animation:none!important}}"

BASE_CSS = """
.sl .nv{fill:var(--sl-navy)}
.sl .bl{fill:var(--sl-blue)}
.sl .gs{fill:none;stroke:var(--sl-surf);stroke-width:6;stroke-linecap:round;stroke-linejoin:round}
.sl .tr,.sl .tr2{fill:none;stroke:var(--sl-navy);stroke-width:6;stroke-linejoin:round}
.sl .tr2{stroke-width:5}
.sl .tsq{fill:var(--sl-navy)}
.sl .tdash{fill:none;stroke:var(--sl-blue);stroke-width:5;stroke-dasharray:14 9}
.sl .tdash2{fill:none;stroke:var(--sl-navy);stroke-width:5}
.sl .tile{fill:var(--sl-tile)}
.sl .mesh{fill:none;stroke:var(--sl-navy);stroke-width:3;opacity:.55}
.sl .stub{fill:none;stroke:var(--sl-navy);stroke-width:5;opacity:.55}
.sl .alt,.sl .rt{fill:none;stroke-linejoin:round}
.sl .alt{stroke:var(--sl-alt);stroke-width:6}
.sl .rt{stroke:var(--sl-blue);stroke-width:8}
.sl .rt-head{fill:var(--sl-blue)}
.sl .sw{fill:var(--sl-surf);stroke:var(--sl-navy);stroke-width:3}
.sl .stb{fill:var(--sl-navy)}
.sl .st0 .stb{fill:var(--sl-blue)}
.sl .gl{fill:none;stroke:var(--sl-surf);stroke-width:7;stroke-linecap:round;stroke-linejoin:round}
.sl .ar{color:var(--sl-navy)}
.sl .ars{color:var(--sl-alt)}
.sl .al{fill:none;stroke:currentColor;stroke-width:7;stroke-linecap:butt}
.sl .ah{fill:currentColor}
.sl .ars .al{stroke-dasharray:11 8}
.sl .pl{fill:none;stroke:var(--sl-pulse);stroke-width:6;stroke-linecap:round;stroke-dasharray:120 1500;stroke-dashoffset:120;opacity:0}
.sl .pl-in{stroke:var(--sl-blue)}
.sl .pl-ch{stroke:var(--sl-blue);stroke-width:22;stroke-linecap:butt}
.sl .pl-alt{stroke:var(--sl-pulse)}
"""


def css(theme, animated):
    vars_ = ";".join("--sl-%s:%s" % (k, v) for k, v in theme.items())
    s = ".sl{%s}" % vars_ + BASE_CSS
    if animated:
        s += "".join(kfs) + "".join(rules) + REDUCED
        s += ".sl.sl-hold *{animation-play-state:paused!important}"
    return s


SCRIPT = """
(function(){
  var svg=document.currentScript.parentNode;
  var still=window.matchMedia&&matchMedia('(prefers-reduced-motion: reduce)');
  var DUR=%s*1000, timer=0, gen=0, rate=1, target=1, raf=0, last=0;
  function stop(){svg.classList.remove('sl-play');}
  function apply(){ if(svg.getAnimations) svg.getAnimations({subtree:true}).forEach(function(a){a.updatePlaybackRate(rate);}); }
  // hover: playback rate eases to 2x in about 180 ms and back to 1x on leave (integrated phase, no jump)
  function tick(ts){ var dt=Math.min(.05,(ts-last)/1000); last=ts; var st=dt/.18;
    if(Math.abs(target-rate)<=st) rate=target; else rate+=target>rate?st:-st;
    apply(); raf=rate!==target?requestAnimationFrame(tick):0; }
  function goal(v){ target=v; if(!raf){ last=performance.now(); raf=requestAnimationFrame(tick); } }
  function play(){ if(still&&still.matches)return; clearTimeout(timer); svg.classList.remove('sl-play'); void svg.getBoundingClientRect(); svg.classList.add('sl-play'); apply();
    var g=++gen; if(svg.getAnimations) Promise.all(svg.getAnimations({subtree:true}).map(function(a){return a.finished;})).then(function(){ if(g===gen) stop(); },function(){});
    timer=setTimeout(stop,DUR*2+400); }
  svg.addEventListener('pointerenter',function(){ goal(2); if(!svg.classList.contains('sl-play'))play(); });
  svg.addEventListener('pointerleave',function(){ goal(1); });
  svg.addEventListener('click',play);
  svg.setAttribute('tabindex','0');
  svg.addEventListener('keydown',function(e){ if(e.key==='Enter'||e.key===' '){e.preventDefault();play();} });
  document.addEventListener('visibilitychange',function(){ svg.classList.toggle('sl-hold',document.hidden); });
  if(!(still&&still.matches))timer=setTimeout(stop,DUR+200); else stop();
})();
""" % T

WM_OFFSET_Y = 0  # the wordmark keeps the PNG's coordinates; the emblem box sits above it
EMB_X, EMB_Y = 148, -130


def svg_doc(kind, theme, animated=False, scripted=False, title="SIMILERA"):
    if kind == "emblem":
        vb = "-30 -30 1630 452"
        body = emblem_body
    elif kind == "wordmark":  # the wordmark alone on the full logo's canvas: the app draws the emblem natively above it
        vb = "108 -170 1650 724"
        body = wm_navy + wm_blue
    else:
        vb = "108 -170 1650 724"
        body = '<g transform="translate(%d %d)">%s</g>%s%s' % (EMB_X, EMB_Y, emblem_body, wm_navy, wm_blue)
    cls = "sl sl-play" if animated else "sl"
    desc = "SIMILERA: a folded letter L as programmable fabric, logic gates on the left, a three-state machine on the right"
    s = '<svg xmlns="http://www.w3.org/2000/svg" class="%s" viewBox="%s" role="img" aria-label="%s">' % (cls, vb, title)
    s += '<title>%s</title><desc>%s</desc>' % (title, desc)
    s += "<style>%s</style>" % css(theme, animated)
    s += body
    if scripted:
        s += "<script><![CDATA[%s]]></script>" % SCRIPT
    s += "</svg>"
    return s


files = {
    "similera-emblem.svg": svg_doc("emblem", LIGHT),
    "similera-emblem-dark.svg": svg_doc("emblem", DARK),
    "similera-logo-full.svg": svg_doc("full", LIGHT),
    "similera-logo-full-dark.svg": svg_doc("full", DARK),
    "similera-wordmark-canvas.svg": svg_doc("wordmark", LIGHT),
    "similera-wordmark-canvas-dark.svg": svg_doc("wordmark", DARK),
    "similera-logo-animated.svg": svg_doc("full", LIGHT, animated=True, scripted=True),
    "similera-logo-animated-dark.svg": svg_doc("full", DARK, animated=True, scripted=True),
}
for name, text in files.items():
    open(OUT + "/" + name, "w", encoding="utf-8").write(text)
    print(name, len(text))

# demo page: both backgrounds, inline copies, one shared script (no in-SVG script)
inline_l = svg_doc("full", LIGHT, animated=True, scripted=False)
inline_d = svg_doc("full", DARK, animated=True, scripted=False)
demo = """<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>SIMILERA logo demo</title>
<meta name="viewport" content="width=device-width,initial-scale=1">
<style>
body{margin:0;font:15px/1.5 system-ui,Segoe UI,Arial,sans-serif;color:#122953;background:#ECF0F6}
.row{padding:28px 5vw;display:flex;flex-direction:column;align-items:center;gap:10px}
.dark{background:#1A1E25;color:#EEF4FC}
.logo{width:min(1200px,92vw)}
.logo.small{width:400px}
.logo svg{width:100%%;height:auto;display:block;cursor:pointer;outline-offset:6px}
p{margin:0;max-width:60ch;text-align:center}
.bar{display:flex;gap:16px;align-items:center;justify-content:center;flex-wrap:wrap}
button{font:inherit;padding:4px 14px;border-radius:6px;border:1px solid currentColor;background:transparent;color:inherit;cursor:pointer}
</style></head><body>
<div class="row"><p>Hover the logo to play one cycle at 2x speed (eased in and out); click to restart it and open sajidlab.org. Reduced-motion settings show the still frame.</p>
<div class="bar"><label><input type="checkbox" id="idle"> idle replay every 12 s (like the MAVILERA beat)</label><button id="replay">replay all</button></div></div>
<div class="row"><div class="logo" data-logo><a href="https://sajidlab.org" title="sajidlab.org" aria-label="SIMILERA, sajidlab.org" style="display:block">%s</a></div></div>
<div class="row dark"><div class="logo" data-logo><a href="https://sajidlab.org" title="sajidlab.org" aria-label="SIMILERA, sajidlab.org" style="display:block">%s</a></div></div>
<div class="row"><div class="logo small" data-logo><a href="https://sajidlab.org" title="sajidlab.org" aria-label="SIMILERA, sajidlab.org" style="display:block">%s</a></div><p>400 px wide</p></div>
<script>
(function(){
  var still=matchMedia('(prefers-reduced-motion: reduce)'); var DUR=%s*1000;
  var logos=[].map.call(document.querySelectorAll('[data-logo]'),function(h){var s=h.querySelector('svg'),timer=0,gen=0,rate=1,target=1,raf=0,last=0;
    function stop(){s.classList.remove('sl-play');}
    function apply(){ s.getAnimations({subtree:true}).forEach(function(a){a.updatePlaybackRate(rate);}); }
    /* hover: exactly 2x playback rate, eased over ~180 ms (the rate is integrated, so the phase never jumps) */
    function tick(ts){ var dt=Math.min(.05,(ts-last)/1000); last=ts; var st=dt/.18; if(Math.abs(target-rate)<=st) rate=target; else rate+=target>rate?st:-st; apply(); raf=rate!==target?requestAnimationFrame(tick):0; }
    function goal(v){ target=v; if(!raf){ last=performance.now(); raf=requestAnimationFrame(tick);} }
    function play(){ if(still.matches)return; clearTimeout(timer); s.classList.remove('sl-play'); void s.getBoundingClientRect(); s.classList.add('sl-play'); apply();
      var g=++gen; Promise.all(s.getAnimations({subtree:true}).map(function(a){return a.finished;})).then(function(){ if(g===gen) stop(); },function(){});
      timer=setTimeout(stop,DUR*2+400);}
    s.addEventListener('pointerenter',function(){ goal(2); if(!s.classList.contains('sl-play'))play(); });
    s.addEventListener('pointerleave',function(){ goal(1); });
    s.addEventListener('keydown',function(e){ if(e.key==='Enter'||e.key===' '){e.preventDefault();play();} });
    s.addEventListener('click',play); s.setAttribute('tabindex','0');
    if(still.matches)stop(); else timer=setTimeout(stop,DUR+200);
    h.__rate=function(){return rate;};
    return {play:play,svg:s,rate:function(){return rate;}};});
  document.getElementById('replay').onclick=function(){logos.forEach(function(l){l.play();});};
  var iv=0; document.getElementById('idle').onchange=function(e){ clearInterval(iv); if(e.target.checked) iv=setInterval(function(){ if(!document.hidden) logos.forEach(function(l){ if(!l.svg.classList.contains('sl-play')) l.play(); }); },12000); };
  document.addEventListener('visibilitychange',function(){logos.forEach(function(l){l.svg.classList.toggle('sl-hold',document.hidden);});});
  window.__logos=logos;
})();
</script></body></html>
""" % (inline_l, inline_d, inline_l, T)
open(OUT + "/logo-demo.html", "w", encoding="utf-8").write(demo)
print("logo-demo.html", len(demo))


