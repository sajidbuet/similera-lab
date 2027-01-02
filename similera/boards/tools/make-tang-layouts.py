#!/usr/bin/env python3
# Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
"""Writes layout.json of the Tang Nano 20K, 4K and 1K, the drawing of the Board pane (run it in the `similera` folder, after make-tang-boards.py).
Places are in millimetres from the board's top left corner, front side, USB socket on the left; where they come from: provenance.md in the board's folder.
No picture was traced; the shapes are our own. The Tang Nano 9K has its own script."""
import json
from pathlib import Path

U = 20  # drawing units per millimetre


class Drawing:
    def __init__(self, board, w, h, left, right, corner):
        self.id, self.S, self.ox, self.oy = board, [], left, 1.6
        self.size = [round((left + w + right) * U), round((h + 3.2) * U)]
        data = json.loads(Path(f"boards/{board}/board.json").read_text(encoding="utf-8"))
        self.by_pin, self.res = {r["pin"]: r for r in data["resources"]}, {r["id"]: r for r in data["resources"]}
        self.add("pcb", 0, 0, w, h, r=corner, color="black")

    def add(self, kind, x, y, w=0.0, h=0.0, **more):
        s = dict(kind=kind, x=round((x + self.ox) * U, 1), y=round((y + self.oy) * U, 1), w=round(w * U, 1), h=round(h * U, 1))
        if "r" in more:
            more["r"] = round(more["r"] * U, 1)
        if "pts" in more:
            more["pts"] = [[round((a + self.ox) * U, 1), round((b + self.oy) * U, 1)] for a, b in more["pts"]]
            s.update(x=0, y=0)
        self.S.append({**s, **more})

    def mid(self, kind, cx, cy, w, h, **more):
        self.add(kind, cx - w / 2, cy - h / 2, w, h, **more)

    def rows(self, x, top, bottom, y1, y2, square, off=46):
        """The two pin rows. A pin that is already another part of the board (an LED, a button, the clock) is only named."""
        for names, y, side in ((top, y1, "top"), (bottom, y2, "bottom")):
            self.add("pinrow", x, y, n=len(names), pitch=2.54 * U, names=names, names_side=side, r=0.82, square=square, names_off=off)
            for i, n in enumerate(names):
                r = self.by_pin.get(n)
                if r and r["group"] == "pins":
                    self.mid("pin", x + 2.54 * i, y, 2.3, 2.3, res=[r["id"]], label=r["label"], on=f"{side.capitalize()} pin row, place {i + 1} from the USB socket")

    def small(self, size, parts):
        """Capacitors (C), resistors (R), beads and diodes (F, D): `name x y`, `|` before the name: upright."""
        for t in parts.split(";"):
            n, x, y = t.split()
            up = n[0] == "|"
            w, h = (size[1], size[0]) if up else size
            self.mid("passive", float(x), float(y), w, h, part="cap" if n.strip("|")[0] == "C" else "res")

    def traces(self, lines, turn, gap):
        for i in range(lines):
            self.add("trace", 0, 0, pts=[(a, b + gap * i) for a, b in turn], color="black")

    def usb(self, x, cy, uart):
        self.add("usb_c", x, cy - 4.47, 7.6, 8.94, label="USB socket: power" + (", loading and serial port" if uart else " and loading"))
        for i, r in enumerate(uart):
            self.mid("pin", x + 4.0, cy - 2.1 + 4.2 * i, 4.2, 3.6, res=[r], label=self.res[r]["label"], on="USB socket (through the USB chip)")

    def write(self):
        drawn = {r for s in self.S for r in s.get("res", [])}
        for r in self.res:
            if r not in drawn:
                self.add("hidden", 0, 0, res=[r], label="not on the two pin rows")
        head = {"layout_format": 1, "board": self.id, "units": f"{U} per millimetre; the board's corner is at ({self.ox * U:.0f}, {self.oy * U:.0f})", "size": self.size,
                "provenance": "own drawing from the maker's published measurements; no picture used or traced; see provenance.md", "polarity_unverified": False}
        rows = ",\n".join("  " + json.dumps(s) for s in self.S)
        text = json.dumps(head, indent=1)[:-2] + ',\n "shapes": [\n' + rows + "\n ]\n}\n"
        json.loads(text)
        out = Path(f"boards/{self.id}/layout.json")
        out.write_text(text, encoding="utf-8", newline="\n")
        print(f"{out}: {len(self.S)} shapes, {self.size}")


def scaled(text, f):
    """`name x y` in picture points -> millimetres on the board."""
    out = []
    for t in text.split(";"):
        n, x, y = t.split()
        a, b = f(float(x), float(y))
        out.append(f"{n} {a:.2f} {b:.2f}")
    return ";".join(out)


C0402, C0603 = (1.0, .55), (1.6, .85)

# ---------------------------------------------------------------------------------------------------------------- Tang Nano 20K
d = Drawing("tang_nano_20k", 54.04, 22.55, 2.1, 2.5, 2.54)
d.traces(5, [(18.9, 11.2), (19.3, 11.2), (19.6, 11.5)], .45)
d.rows(2.61, "5V GND 76 80 42 41 56 54 51 48 55 49 86 79 GND 3V3 72 71 53 52".split(), "73 74 75 85 77 15 16 27 28 25 26 29 30 31 17 20 19 18 3V3 GND".split(), 1.11, 21.43, -1)
d.small(C0402, "|R 7.31 7.24;C 20.39 13.04;|R 18.39 19.46;|C 9.41 16.71;|C 8.01 16.72;R 28.53 9.37;R 34.44 7.96;C 20.39 8.61;|R 7.31 13.84;R 31.44 7.96;|C 22.28 6.26;|R 7.31 8.66;|C 13.76 16.71;|C 8.71 16.72;"
        "|C 24.88 6.27;|C 7.31 15.29;|D 7.42 10.31;C 20.39 12.01;|D 7.42 12.17;|R 13.04 16.71;|R 40.71 5.70;|R 17.34 16.71;|R 12.31 16.71;|R 10.86 16.71;|R 16.64 16.71;|R 11.59 16.71;|C 23.17 6.27;"
        "R 28.53 10.08;C 28.53 8.66;R 35.94 7.96;|R 15.21 16.71;|C 10.14 16.72;|C 14.51 16.71;C 20.34 10.25;R 20.39 7.79;|R 40.73 7.11;C 20.39 9.45;R 29.94 7.96;R 32.94 7.96;|R 15.91 16.71;|C 7.31 16.71;R 20.39 11.04;|C 24.02 6.27")
for y in (7.83, 10.65):
    d.mid("chip", 42.34, y, 1.0, 2.5, label="Protection of the HDMI lines")
d.mid("chip", 24.32, 10.81, 5.0, 5.0, label="USB chip", qfn=10)
d.mid("chip", 32.94, 11.14, 6.0, 5.0, label="Flash memory")
d.mid("chip", 20.37, 6.46, 1.5, 1.5, label="Audio amplifier")
d.mid("chip", 28.38, 12.18, 1.6, 2.2, label="", look="coil")
d.mid("chip", 26.98, 6.43, 2.0, 1.6, label="", look="crystal")
for x in (29.94, 31.83, 33.86, 35.84):
    d.add("via", x, 5.86, r=.45)
for y in (18.16, 19.64):
    d.add("via", 8.07, y, r=.45)
for x in (18.01, 20.21):
    d.add("via", x, 3.67, r=.6)
d.mid("fpga", 13.61, 10.40, 10.0, 10.0, label="FPGA", qfn=22)
for i, x in enumerate((9.65, 11.11, 12.58, 14.06, 15.52, 16.98)):
    d.add("led", x, 18.92, .8, 1.6, r=.42, res=[f"led{i}"], label=f"LED {i}", color="orange", up=True)
d.add("status_led", 38.36, 6.29, 2.0, 2.0, r=.6, label="", ref="colour LED WS2812 (not simulated)", color="white", on=False)
d.add("button", 3.17, 4.10, 4.0, 3.0, r=1.5, res=["btn_s2"], label="S2", look="smd")
d.add("button", 3.17, 18.48, 4.0, 3.0, r=1.5, res=["btn_s1"], label="S1", look="smd")
d.add("button", 38.35, 10.81, 3.0, 4.0, r=1.5, label="", ref="update of the USB chip", look="smd")
d.usb(-1.8, 11.25, ["uart_tx", "uart_rx"])
d.add("hdmi", 45.0, 3.8, 11.2, 15.0, n=19, label="HDMI socket")
d.add("fpc", 19.4, 14.3, 23.5, 5.5, n=40, contacts="top", latch="white", label="Connector for a display (40 lines)")
d.write()

# ---------------------------------------------------------------------------------------------------------------- Tang Nano 4K
P4 = 21.11  # points per millimetre of the maker's placement drawing at 110 dots per inch; pin pitch 53.62 points = 2.54 mm
at4 = lambda x, y: ((x - 10) / P4, (y - 213) / P4)
d = Drawing("tang_nano_4k", 60.0, 22.86, 1.9, 3.1, .5)
d.traces(9, [(34.4, 7.0), (34.9, 7.0), (35.3, 7.4)], .6)
d.traces(8, [(46.8, 7.6), (47.3, 7.6), (47.7, 8.0)], .7)
d.rows(5.40, "14 7 4 3 6 3V3 2V5 44 46 1 48 47 43 42 41 40 39 10 35 34 32 31".split(), "15 5V GND GND 1V8 2 33 8 9 16 13 17 18 19 20 21 22 23 27 28 29 30".split(), 1.27, 21.59, -1)
d.small(C0402, scaled(
    "C 674 291;C 674 311;R 674 330;R 674 350;R 674 370;C 674 391;C 674 411;C 674 431;R 674 450;C 674 476;C 674 495;R 674 515;C 674 534;C 674 554;R 674 574;C 674 596;"
    "R 191 380;C 191 399;R 191 419;R 191 439;R 191 458;C 191 477;C 191 496;C 191 515;R 497 348;C 497 367;R 497 386;R 497 405;C 497 424;R 400 512;C 400 532;R 400 551;R 443 512;C 443 532;R 443 551;"
    "R 356 606;R 356 626;R 773 343;F 884 276;C 884 295;C 884 314;C 884 333;C 884 351;R 928 276;R 928 295;C 928 314;C 928 333;C 928 351;C 928 371;C 928 390;C 928 408;C 928 427;C 928 446;C 928 464;C 928 483;C 928 503;"
    "C 928 522;C 928 542;C 884 522;C 884 542;R 890 565;R 890 586;C 890 608;F 890 631;R 976 351;R 976 382;R 976 399;R 976 428;R 976 446;R 976 474;R 976 492;R 976 522;F 976 547;C 976 567;"
    "C 1027 522;R 1027 541;R 1027 560;R 1027 578;F 1027 597;D 1027 616;C 1027 635;F 495 601;"
    "|C 187 301;|R 232 301;|R 254 301;|D 275 301;|D 297 301;|D 318 301;|D 339 301;|C 361 301;|R 187 350;|R 209 350;|R 228 350;|R 247 350;|R 267 350;|C 287 350;|C 362 353;|C 383 353;|R 402 353;|F 423 353;"
    "|C 340 396;|R 359 396;|C 378 396;|R 402 396;|C 423 396;|C 254 545;|C 274 545;|C 298 545;|C 317 545;|R 181 589;|C 203 589;|R 224 589;|C 245 589;|C 267 589;|C 293 589;|C 317 589;|R 517 502;|C 517 545;|F 386 611;|C 852 288", at4))
d.small(C0603, scaled("C 490 447;C 490 472;C 490 579;C 362 579;|C 356 456;F 491 622", at4))
for n, (x, y, w, h) in enumerate(((452, 383, 1.6, 2.8), (484, 524, 1.6, 2.8), (359, 524, 1.6, 2.8), (207, 546, 2.8, 1.6))):
    d.mid("chip", *at4(x, y), w, h, label="", look="coil")
for x, y in ((410, 301), (488, 301), (426, 604)):
    d.mid("chip", *at4(x, y), 1.4, 2.9, label="Voltage regulator", legs=1)
d.mid("chip", *at4(955, 609), 1.6, 2.9, label="Voltage regulator", legs=2)
for y in (391, 466):
    d.mid("chip", *at4(1029, y), 1.0, 2.5, label="Protection of the HDMI lines")
d.mid("chip", *at4(326, 353), 2.0, 1.6, label="", look="crystal")
d.mid("chip", *at4(794, 301), 3.2, 2.5, label="27 MHz clock", look="crystal", res=["clk"])
d.mid("chip", *at4(274, 459), 4.0, 4.0, label="USB chip", qfn=8)
d.mid("chip", *at4(416, 460), 3.0, 3.0, label="Power supply chip", qfn=5)
d.mid("chip", *at4(793, 580), 6.0, 5.0, label="Flash memory")
d.mid("fpga", *at4(793, 444), 6.6, 6.6, label="FPGA", qfn=12)
for x in (145, 165):
    d.add("via", *at4(x, 341), r=.3)
d.add("led", *at4(986, 280), 1.6, .8, r=.42, res=["led0"], label="LED", color="green")
d.add("status_led", *at4(209, 301), .8, 1.6, r=.42, label="", ref="light of the USB chip", color="green", up=True)
d.add("button", *at4(48, 278), 3.0, 4.0, r=1.5, res=["btn_s1"], label="S1", look="smd")
d.add("button", *at4(48, 632), 3.0, 4.0, r=1.5, res=["btn_s2"], label="S2", look="smd")
d.usb(-1.5, 11.43, [])
d.add("hdmi", 51.1, 3.9, 11.6, 15.0, n=19, label="HDMI socket")
d.add("fpc", 25.0, 3.2, 5.0, 16.2, n=24, contacts="left", latch="white", label="Connector for a camera (24 lines)")
d.write()

# ---------------------------------------------------------------------------------------------------------------- Tang Nano 1K
P1 = 15.36  # the same for this board; its drawing stands upright with the USB socket at the top, so it is turned to the left here
at1 = lambda x, y: ((y - 7) / P1, (806 - x) / P1)
turned = lambda text: ";".join(("|" + t if t[0] != "|" else t[1:]) for t in text.split(";"))
d = Drawing("tang_nano_1k", 58.34, 21.29, 1.5, 0.9, 1.6)
d.traces(9, [(24.2, 13.4), (24.9, 13.4), (25.4, 12.9)], .35)
d.traces(16, [(31.3, 9.3), (31.9, 9.3), (32.3, 9.7)], .28)
for x, y in ((543, 91), (740, 91)):
    d.add("pinrow", *at1(x, y), n=1, pitch=2.54 * U, names=[""], names_side="top", r=.75, square=-1)
d.rows(8.07, "44 GND GND 3V3 3V3 - - - 40 41 38 39 42 35 34 20 19 29 30 31".split(), "13 5V 5V GND GND 47 45 46 11 9 10 24 23 22 18 17 16 15 27 28".split(), 1.76, 19.53, 19, 54)
for x in (504, 779):
    d.add("pinrow", *at1(x, 91), n=1, pitch=2.54 * U, names=[""], names_side="top", r=.82, square=-1)
d.small(C0402, scaled(turned(
    "C 550 216;C 550 229;R 550 242;C 550 255;C 550 268;C 550 281;C 550 293;F 550 357;C 550 393;R 550 407;R 550 421;R 550 463;R 550 482;F 550 496;C 550 510;C 550 524;C 550 538;R 606 878;"
    "C 588 213;C 588 226;C 588 239;R 588 252;C 588 265;R 588 297;R 625 285;C 625 335;C 728 179;R 728 192;R 728 206;R 728 236;R 728 249;C 738 412;C 738 426;F 738 440;F 738 456;C 738 470;"
    "|C 590 153;|R 604 153;|C 617 153;|C 631 153;|R 645 153;|R 658 153;|R 672 153;|R 685 153;|R 699 153;|R 713 153;|C 727 153;|C 652 287;|C 665 287;|C 652 329;|C 665 329;"
    "|R 581 365;|R 594 365;|R 608 365;|R 624 365;|C 636 365;|R 650 365;|R 664 365;|C 596 556;|C 596 588;|C 596 621;|C 596 655;|C 596 687;|C 596 721;|R 534 852;|R 617 852;|C 630 852"), at1))
d.small(C0603, scaled(turned("C 550 374;C 560 722;C 567 882;C 588 281;F 596 195;C 738 396;C 738 489;|C 582 510"), at1))
d.mid("chip", *at1(552, 156), 2.8, 1.8, label="", look="coil")
d.mid("chip", *at1(566, 761), 3.0, 3.0, label="", look="coil")
for x, y in ((552, 194), (564, 803)):
    d.mid("chip", *at1(x, y), 1.3, 1.8, label="", look="diode")
for x, y, n in ((560, 566, 2), (560, 622, 2), (560, 680, 1), (574, 844, 3)):
    d.mid("chip", *at1(x, y), 2.9, 1.6, label="Voltage regulator" if n < 3 else "Supply of the display light", legs=n, feet="bottom")
d.mid("chip", *at1(625, 310), 1.6, 2.0, label="", look="crystal")
d.mid("chip", *at1(565, 327), 2.5, 3.2, label="27 MHz clock", look="crystal", res=["clk"])
d.mid("chip", *at1(655, 216), 4.0, 4.0, label="USB chip", qfn=8)
d.mid("fpga", *at1(649, 448), 6.0, 6.0, label="FPGA", qfn=12)
# the empty place for a memory chip
x0, y0 = at1(752, 302)
x1, y1 = at1(678, 339)
d.add("silkline", 0, 0, pts=[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)])
for y in (276, 364):
    for x in (687, 706, 725, 744):
        d.mid("passive", *at1(x, y), 1.7, .6, part="pad")
for y in (147, 164):
    d.add("via", *at1(745, y), r=.3)
d.add("rgbled", *at1(552, 441), 1.5, 1.6, r=.55, res=["led_r", "led_g", "led_b"], label="RGB LED")
d.add("status_led", *at1(728, 221), .8, 1.6, r=.42, label="", ref="light of the USB chip", color="green", up=True)
d.add("button", *at1(760, 42), 3.0, 4.0, r=1.5, res=["btn_b"], label="B", look="smd")
d.add("button", *at1(526, 42), 3.0, 4.0, r=1.5, res=["btn_a"], label="A", look="smd")
d.usb(-1.1, 10.61, [])
d.add("fpc", 32.9, 3.7, 24.4, 5.2, n=40, contacts="bottom", latch="white", label="Connector for a display (40 lines)")
d.write()
