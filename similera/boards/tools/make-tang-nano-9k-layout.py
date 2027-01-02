#!/usr/bin/env python3
# Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
"""Writes boards/tang_nano_9k/layout.json, the drawing of the Board pane (run it in the `similera` folder). Places are in millimetres from the board's top
left corner, front side, USB socket on the left; where they come from: boards/tang_nano_9k/provenance.md. No picture was traced; the shapes are our own."""
import json
from pathlib import Path

U = 20                      # drawing units per millimetre
OX, OY = 1.9, 1.6           # room for the USB socket on the left and the pin numbers above
W, H = 70.0, 26.0           # the board
CW, CH = OX + 74.7, OY + H + 1.6
S = []


def add(kind, x, y, w=0.0, h=0.0, **more):
    s = dict(kind=kind, x=round((x + OX) * U, 1), y=round((y + OY) * U, 1), w=round(w * U, 1), h=round(h * U, 1))
    if "r" in more:
        more["r"] = round(more["r"] * U, 1)
    if "pts" in more:
        more["pts"] = [[round((a + OX) * U, 1), round((b + OY) * U, 1)] for a, b in more["pts"]]
        s.update(x=0, y=0)
    S.append({**s, **more})


def mid(kind, cx, cy, w, h, **more):
    add(kind, cx - w / 2, cy - h / 2, w, h, **more)


board = json.loads(Path("boards/tang_nano_9k/board.json").read_text(encoding="utf-8"))
BY_PIN = {r["pin"]: r for r in board["resources"]}

add("pcb", 0, 0, W, H, r=2.54, color="black")
# some copper lines, only to look like a board (not the real ones)
for i in range(6):
    add("trace", 0, 0, pts=[(32.4, 9.4 + .3 * i), (33.6, 9.4 + .3 * i), (34.4, 8.6 + .3 * i)], color="black")
for i in range(8):
    add("trace", 0, 0, pts=[(50.9, 10.6 + .45 * i), (53.4, 10.6 + .45 * i), (54.4, 9.9 + .45 * i)], color="black")
for x in (67.44,):
    for y in (2.65, 23.45):
        add("hole", x, y, r=1.95)

# pin rows: first pin beside the USB socket, 2.54 mm apart
TOP = "63 86 85 84 83 82 81 80 79 77 76 75 74 73 72 71 70 5V 48 49 31 32 GND 3V3".split()
BOTTOM = "38 37 36 39 25 26 27 28 29 30 33 34 40 35 41 42 51 53 54 55 56 57 68 69".split()
for names, y, side in ((TOP, 1.59, "top"), (BOTTOM, 24.41, "bottom")):
    add("pinrow", 2.56, y, n=24, pitch=2.54 * U, names=names, names_side=side, r=0.82)
    for i, n in enumerate(names):
        if n in BY_PIN:
            r = BY_PIN[n]
            mid("pin", 2.56 + 2.54 * i, y, 2.3, 2.3, res=[r["id"]], label=r["label"], on=f"{side.capitalize()} pin row, place {i + 1} from the USB socket")

# small parts: capacitors, resistors (0402, 0603, 0805) at their places
C0402_H = [(8.6, 21.4), (16.9, 21.8), (16.9, 22.8), (16.9, 19.8), (16.9, 20.8), (8.6, 6.6), (8.6, 4.3), (44.3, 15.2), (14.1, 10.5), (18.6, 8.2), (8.6, 20.4), (8.6, 3.3), (8.6, 10.3), (8.6, 11.5),
           (8.6, 12.6), (14.1, 4.9), (8.6, 19.2), (55.9, 15.1), (55.9, 14.1), (58.5, 19.7), (55.9, 16.1), (55.9, 11.2), (55.9, 13.2), (55.9, 9.2), (55.9, 12.2), (58.5, 18.6), (55.9, 10.2)]
C0402_V = [(11.5, 14.0), (12.3, 22.2), (15.4, 22.2), (36.0, 7.8), (34.8, 7.8), (37.3, 4.4), (40.4, 13.3), (27.6, 4.4), (36.2, 4.4), (31.2, 4.4), (34.8, 10.8), (40.4, 9.4), (11.2, 22.2), (13.3, 22.2),
           (17.6, 4.4), (32.1, 4.4), (16.6, 14.0)]
R0402_H = [(14.1, 12.6), (8.6, 5.3), (20.5, 8.2), (36.7, 5.9), (42.4, 15.2), (25.5, 6.8), (23.5, 6.8), (16.1, 10.5), (14.1, 11.5), (16.1, 12.6), (16.9, 18.6), (8.6, 8.8), (8.6, 7.6), (16.1, 11.6), (8.6, 17.1),
           (8.6, 18.2), (8.6, 16.0), (8.6, 13.8), (14.1, 3.9), (58.5, 8.2), (8.6, 14.9), (58.6, 16.3), (58.6, 17.5), (58.6, 15.2)]
R0402_V = [(28.6, 4.4), (19.6, 4.4), (37.3, 7.8), (45.5, 4.8), (45.2, 12.8), (40.4, 15.2), (45.5, 7.5), (46.9, 7.5), (46.9, 4.9), (16.6, 4.4), (18.6, 4.4), (12.6, 14.0), (10.3, 13.9), (14.2, 14.0), (15.5, 14.0),
           (14.4, 22.2), (15.6, 4.4), (34.8, 14.0), (39.3, 9.4), (40.4, 11.3)]
C0603_H = [(49.9, 8.2), (53.0, 8.2), (11.2, 3.5), (43.2, 13.0), (11.2, 8.5), (11.2, 7.1), (11.1, 11.8), (9.1, 22.6), (36.9, 11.2), (36.9, 9.7)]
C0603_V = [(24.8, 4.8), (33.4, 4.9), (31.1, 21.8), (22.9, 21.8), (23.3, 4.8), (26.4, 4.8), (29.9, 4.9), (35.0, 4.9), (24.4, 21.8), (21.8, 4.8), (29.5, 21.8)]
for part, size, flat, up in (("cap", (1.0, .55), C0402_H, C0402_V), ("res", (1.0, .55), R0402_H, R0402_V), ("cap", (1.6, .85), C0603_H, C0603_V)):
    for x, y in flat:
        mid("passive", x, y, *size, part=part)
    for x, y in up:
        mid("passive", x, y, size[1], size[0], part=part)

# chips. No maker's name, logo or marking on any of them
for x, y, w, h in ((42.8, 10.3, 1.6, 2.9), (49.0, 5.7, 1.6, 2.9)):
    mid("chip", x, y, w, h, label="Voltage regulator", soic=True, legs=3 if x > 45 else 2)
for x, y in ((58.3, 10.1), (58.3, 13.3)):
    mid("chip", x, y, 1.0, 2.5, label="Protection of the HDMI lines")
mid("chip", 41.5, 5.8, 6.0, 5.0, label="Flash memory")
mid("chip", 12.7, 18.2, 4.0, 4.0, label="USB chip", qfn=8)
mid("chip", 15.3, 7.7, 3.0, 3.0, label="Power supply chip", qfn=5)
mid("chip", 52.9, 5.4, 3.0, 3.0, label="", look="coil")
for x, y in ((11.4, 5.1), (19.2, 6.2), (11.4, 10.1)):
    mid("chip", x, y, 2.0, 1.25, label="", look="coil")
mid("chip", 56.2, 5.7, 1.7, 2.8, label="", look="diode")
mid("chip", 45.5, 10.1, 1.25, 1.8, label="", look="diode")
mid("chip", 19.2, 19.6, 1.6, 2.0, label="", look="crystal")
mid("chip", 37.6, 13.7, 3.2, 2.5, label="27 MHz clock", look="crystal", res=["clk"])
mid("fpga", 26.68, 13.41, 10.0, 10.0, label="FPGA", qfn=22)

# lights: all orange (maker's parts list); 1 to 6 from top to bottom
for i in range(6):
    add("led", 18.84, 9.65 + 1.52 * i, 1.6, 0.8, r=0.42, res=[f"led{i}"], label=f"LED {i + 1}", color="orange")
add("status_led", 19.1, 22.0, 1.6, 0.8, r=0.42, label="", ref="power light", color="orange", on=True)

# buttons
for name, y in (("S1", 4.85), ("S2", 21.05)):
    add("button", 3.64, y, 4.0, 3.0, r=1.5, res=[f"btn_{name.lower()}"], label=name, look="smd")

# sockets
add("usb_c", -1.8, 8.55, 7.6, 8.94, label="USB socket: power, loading and serial port")
mid("pin", 2.2, 10.9, 4.2, 3.6, res=["uart_tx"], label=BY_PIN["17"]["label"], on="USB socket (through the USB chip)")
mid("pin", 2.2, 15.1, 4.2, 3.6, res=["uart_rx"], label=BY_PIN["18"]["label"], on="USB socket (through the USB chip)")
add("hdmi", 62.0, 5.5, 12.6, 15.0, n=19, label="HDMI socket")
add("fpc", 33.2, 17.1, 23.4, 5.4, n=40, contacts="top", latch="white", label="Connector for a display (40 lines)")
add("fpc", 47.3, 9.8, 4.0, 6.4, n=8, contacts="left", latch="black", label="Connector for a small display (8 lines)")
mid("pin", 49.3, 13.0, 3.6, 5.6, res=["p47"], label=BY_PIN["47"]["label"], on="Connector for a small display")
for p in ("19", "20", "50"):
    add("hidden", 0, 0, res=[f"p{p}"], label="not on the two pin rows")

out = Path("boards/tang_nano_9k/layout.json")
head = {"layout_format": 1, "board": "tang_nano_9k", "units": f"{U} per millimetre; the board's corner is at ({OX * U:.0f}, {OY * U:.0f})", "size": [round(CW * U), round(CH * U)],
        "provenance": "own drawing from the maker's published measurements; no picture used or traced; see provenance.md", "polarity_unverified": False}
rows = ",\n".join("  " + json.dumps(s) for s in S)
text = json.dumps(head, indent=1)[:-2] + ',\n "shapes": [\n' + rows + "\n ]\n}\n"
json.loads(text)
out.write_text(text, encoding="utf-8", newline="\n")
print(f"{out}: {len(S)} shapes, {head['size']}")
