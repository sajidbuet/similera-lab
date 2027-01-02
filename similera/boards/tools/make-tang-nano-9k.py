#!/usr/bin/env python3
# Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
"""Writes boards/tang_nano_9k/board.json (run it in the `similera` folder). Where each fact comes from: boards/tang_nano_9k/provenance.md."""
import json
from pathlib import Path

R = []


def add(id, port, pin, group, dir, label, **more):
    bank = 3 if pin <= 16 or pin >= 79 else 2 if pin <= 47 else 1
    base, index = (port.split("[")[0], int(port.split("[")[1][:-1])) if "[" in port else (port, None)
    r = dict(id=id, port=port, base=base, pin=str(pin), group=group, dir=dir, std="LVCMOS18" if bank == 3 else "LVCMOS33", bank=bank, label=label, **more)
    if index is not None:
        r["index"] = index
    R.append(r)


add("clk", "clk", 52, "clock_signal", "in", "27 MHz clock", pull="UP")
for i, p in enumerate([10, 11, 13, 14, 15, 16]):
    add(f"led{i}", f"led[{i}]", p, "leds", "out", f"LED {i + 1}", active="low", pull="UP", drive=8)
add("btn_s1", "btn_s1", 4, "buttons", "in", "Button S1", active="low", pull="UP")
add("btn_s2", "btn_s2", 3, "buttons", "in", "Button S2", active="low", pull="UP")
add("uart_tx", "uart_tx", 17, "usb_uart", "out", "USB serial port, from the FPGA to the PC", pull="UP", drive=8)
add("uart_rx", "uart_rx", 18, "usb_uart", "in", "USB serial port, from the PC to the FPGA", pull="UP")
SHARED = {33: "display DE", 34: "display VS", 35: "display clock", 36: "memory card clock", 37: "memory card CMD", 38: "memory card DAT3", 39: "memory card DAT0", 40: "display HS",
          41: "display B7", 42: "display B6", 47: "small display enable", 48: "small display CS", 49: "small display RS", 51: "display B5", 53: "display B4", 54: "display B3", 55: "display G7",
          56: "display G6", 57: "display G5", 68: "display G4, HDMI", 69: "display G3, HDMI", 70: "display G2, HDMI", 71: "display R7, HDMI", 72: "display R6, HDMI", 73: "display R5, HDMI",
          74: "display R4, HDMI", 75: "display R3, HDMI", 76: "small display clock", 77: "small display data", 86: "display backlight"}
for p in [19, 20, *range(25, 43), 47, 48, 49, 50, 51, 53, 54, 55, 56, 57, 63, *range(68, 78), *range(79, 87)]:
    note = f" ({SHARED[p]})" if p in SHARED else ""
    add(f"p{p}", f"p{p}", p, "pins", "inout", f"Pin {p}{note}{', 1.8 V' if p >= 79 else ''}")

board = {
    "pack_format": 1, "kind": "board", "revision": 1, "id": "tang_nano_9k", "title": "Tang Nano 9K", "vendor": "Sipeed",
    "device_pack": {"id": "gowin", "min_revision": 1, "max_revision": 1},
    "part": {"name": "GW1NR-LV9QN88PC6/I5", "package": "QN88P", "speed": "C6/I5"},
    "clock": {"resource": "clk", "port": "clk", "pin": "52", "mhz": 27.0, "std": "LVCMOS33"},
    "constraints": {"dialect": "gowin-cst"},
    "parts": [{"id": "uart", "model": "uart", "label": "USB serial port", "roles": {"to_fpga": "uart_rx", "from_fpga": "uart_tx"}}],
    "resources": R,
    "reserved_pins": {"59 60 61 62": "the board's flash memory", "5 6 7 8": "the programming connection (JTAG)", "9": "the chip's restart pin", "87 88": "the chip's start-up mode"},
    "licence": {"pin_data": "own table of pin numbers; sources in provenance.md"},
    "status": {"tested_on_board": True, "build_only": False, "note": "Loaded and run on one board of the author on 2027-01-02 (LEDs, serial port, clock, block memory, multiplier); S1 and S2 were not pressed"},
}
out = Path("boards/tang_nano_9k/board.json")
out.parent.mkdir(exist_ok=True)
head = {k: v for k, v in board.items() if k != "resources"}
text = json.dumps(head, indent=2)
rows = ",\n".join("    " + json.dumps(r) for r in R)
text = text.replace('  "reserved_pins"', f'  "resources": [\n{rows}\n  ],\n  "reserved_pins"')
json.loads(text)
out.write_text(text + "\n", encoding="utf-8", newline="\n")
print(f"{out}: {len(R)} resources")
