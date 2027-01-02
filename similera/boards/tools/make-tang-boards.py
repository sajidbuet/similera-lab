#!/usr/bin/env python3
# Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
"""Writes board.json of the Tang Nano 20K, 4K and 1K (run it in the `similera` folder). Where each fact comes from: provenance.md in the board's folder.
The Tang Nano 9K has its own script. The bank of each pin is read from core/tiles/<chip>.json (Apicula) and was compared with the maker's schematic."""
import json
from pathlib import Path

UP, OFF = "UP", "NONE"


def board(id, title, chip, package, part, speed, volts, clock, rows, shared, reserved, parts=(), note=""):
    banks = json.loads(Path(f"core/tiles/{chip}.json").read_text(encoding="utf-8"))["packages"][package]
    out = []
    for rid, port, pin, group, dir, label, more in rows:
        bank = int(banks[str(pin)][0])
        base, index = (port.split("[")[0], int(port.split("[")[1][:-1])) if "[" in port else (port, None)
        r = dict(id=rid, port=port, base=base, pin=str(pin), group=group, dir=dir, std="LVCMOS" + volts[bank], bank=bank, label=label, **more)
        if index is not None:
            r["index"] = index
        out.append(r)
    for pin, what in shared.items():
        v = volts[int(banks[str(pin)][0])]
        extra = ", ".join(x for x in (what, "" if v == "33" else f"{v[0]}.{v[1]} V") if x)
        out.append(dict(id=f"p{pin}", port=f"p{pin}", base=f"p{pin}", pin=str(pin), group="pins", dir="inout", std="LVCMOS" + v, bank=int(banks[str(pin)][0]), label=f"Pin {pin}" + (f" ({extra})" if extra else "")))
    used = [r["pin"] for r in out]
    kept = [p for k in reserved for p in k.split()]
    assert len(used) == len(set(used)) and not set(used) & set(kept), (id, used)
    assert set(used) | set(kept) == set(banks), (id, sorted(set(banks) - set(used) - set(kept), key=int))
    clk = out[0]
    head = {
        "pack_format": 1, "kind": "board", "revision": 1, "id": id, "title": title, "vendor": "Sipeed",
        "device_pack": {"id": "gowin", "min_revision": 1, "max_revision": 1},
        "part": {"name": part, "package": package, "speed": speed},
        "clock": {"resource": "clk", "port": "clk", "pin": str(clock), "mhz": 27.0, "std": clk["std"]},
        "constraints": {"dialect": "gowin-cst"}, "parts": list(parts),
        "reserved_pins": reserved,
        "licence": {"pin_data": "own table of pin numbers; sources in provenance.md"},
        "status": {"tested_on_board": False, "build_only": True, "note": note or "SIMILERA builds the bitstream for this board, but cannot load it into the board yet; no design of SIMILERA has run on this board"},
    }
    lines = ",\n".join("    " + json.dumps(r) for r in out)
    text = json.dumps(head, indent=2).replace('  "reserved_pins"', f'  "resources": [\n{lines}\n  ],\n  "reserved_pins"')
    json.loads(text)
    f = Path(f"boards/{id}/board.json")
    f.parent.mkdir(exist_ok=True)
    f.write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"{f}: {len(out)} resources, {len(kept)} pins not offered")


def clk(pin):
    return ("clk", "clk", pin, "clock_signal", "in", "27 MHz clock", dict(pull=UP))


# ---- Tang Nano 20K: every bank 3.3 V; the buttons connect their pin to 3.3 V, 1 kohm to ground is on the board
board("tang_nano_20k", "Tang Nano 20K", "GW2A-18C", "QN88", "GW2AR-LV18QN88C8/I7", "C8/I7", {b: "33" for b in range(8)}, 4,
      [clk(4)] + [(f"led{i}", f"led[{i}]", 15 + i, "leds", "out", f"LED {i}", dict(active="low", pull=UP, drive=8)) for i in range(6)]
      + [("btn_s1", "btn_s1", 88, "buttons", "in", "Button S1", dict(active="high", pull=OFF)), ("btn_s2", "btn_s2", 87, "buttons", "in", "Button S2", dict(active="high", pull=OFF)),
         ("uart_tx", "uart_tx", 69, "usb_uart", "out", "USB serial port, from the FPGA to the PC", dict(pull=UP, drive=8)),
         ("uart_rx", "uart_rx", 70, "usb_uart", "in", "USB serial port, from the PC to the FPGA", dict(pull=UP))],
      {10: "clock generator", 11: "clock generator", 13: "clock generator, USB chip", 25: "display HS", 26: "display VS", 27: "display B7", 28: "display B6", 29: "display B5", 30: "display B4",
       31: "display B3", 32: "display G7", 33: "HDMI", 34: "HDMI", 35: "HDMI", 36: "HDMI", 37: "HDMI", 38: "HDMI", 39: "HDMI", 40: "HDMI", 41: "display R4", 42: "display R3",
       48: "display DE", 49: "display backlight", 51: "audio amplifier on", 52: "HDMI data line", 53: "HDMI clock line", 54: "audio data", 55: "audio left/right", 56: "audio bit clock",
       71: "", 72: "", 73: "", 74: "", 75: "USB chip", 76: "USB chip", 77: "display clock", 79: "colour LED WS2812", 80: "memory card DAT2", 81: "memory card DAT3", 82: "memory card CMD",
       83: "memory card clock", 84: "memory card DAT0", 85: "memory card DAT1", 86: "USB chip"},
      {"57 59 60 61 62 63": "the board's flash memory", "5 6 7 8": "the programming connection (JTAG)", "9": "the chip's restart pin"},
      parts=[{"id": "uart", "model": "uart", "label": "USB serial port", "roles": {"to_fpga": "uart_rx", "from_fpga": "uart_tx"}}])

# ---- Tang Nano 4K: one LED, lit by a high level; buttons to ground in the 1.8 V bank
board("tang_nano_4k", "Tang Nano 4K", "GW1NS-4", "QN48P", "GW1NSR-LV4CQN48PC6/I5", "C6/I5", {0: "33", 1: "33", 2: "25", 3: "18"}, 45,
      [clk(45), ("led0", "led", 10, "leds", "out", "LED", dict(active="high", pull=OFF, drive=8)),
       ("btn_s1", "btn_s1", 14, "buttons", "in", "Button S1", dict(active="low", pull=UP)), ("btn_s2", "btn_s2", 15, "buttons", "in", "Button S2", dict(active="low", pull=UP))],
      {13: "", 16: "camera D4", 17: "camera D0", 18: "camera D3", 19: "camera D1", 20: "camera D2", 21: "camera", 22: "camera", 23: "camera D5", 27: "HDMI", 28: "HDMI", 29: "HDMI", 30: "HDMI", 31: "HDMI", 32: "HDMI",
       33: "camera clock", 34: "HDMI", 35: "HDMI", 39: "camera D6", 40: "camera D7", 41: "camera pixel clock", 42: "camera HSYNC", 43: "camera VSYNC", 44: "camera SCL", 46: "camera SDA"},
      {"1 2 8 9 47 48": "the board's flash memory", "3 4 6 7": "the programming connection (JTAG)"})

# ---- Tang Nano 1K: one RGB LED, lit by low levels; buttons A and B to ground; both banks 3.3 V
board("tang_nano_1k", "Tang Nano 1K", "GW1NZ-1", "QN48", "GW1NZ-LV1QN48C6/I5", "C6/I5", {0: "33", 1: "33"}, 47,
      [clk(47)] + [(f"led_{c}", f"led_{c}", p, "rgb_leds", "out", f"RGB LED, {n}", dict(active="low", pull=UP, drive=8)) for c, p, n in (("r", 9, "red"), ("g", 11, "green"), ("b", 10, "blue"))]
      + [("btn_a", "btn_a", 13, "buttons", "in", "Button A", dict(active="low", pull=UP)), ("btn_b", "btn_b", 44, "buttons", "in", "Button B", dict(active="low", pull=UP))],
      {6: "place for a memory chip", 8: "display clock", 14: "display backlight", 15: "display G2", 16: "display G3", 17: "display G4", 18: "display G5", 19: "display B0", 20: "display B1", 21: "display DE", 22: "display B2",
       23: "display B3", 24: "display B4", 27: "display G1", 28: "display G0", 29: "display R4", 30: "display R3", 31: "display R2", 32: "display VS", 33: "display HS", 34: "display R1", 35: "display R0",
       38: "place for a memory chip", 39: "place for a memory chip", 40: "place for a memory chip", 41: "place for a memory chip"},
      {"3 4 5 7": "the programming connection (JTAG)", "48": "the chip's restart pin", "42 43": "the chip's start-up mode", "45 46": "the chip's ready and done signals"})
