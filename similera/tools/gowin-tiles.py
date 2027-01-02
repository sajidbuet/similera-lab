#!/usr/bin/env python3
# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
"""Writes the tile map of a Gowin chip for the Device View and the I/O bank table: `core/tiles/<chip>.json`.

    <bundle>/gowin/python3.exe -I -B tools/gowin-tiles.py <bundle> GW1N-9C GW1NR-9C QFN88P=QN88P

Arguments: the tool bundle (its `gowin/lib` holds Apicula with the chip data), the chip, the device whose pin table is used, and the packages
(Apicula's name = the pack's name). Source: Project Apicula (MIT); only what stands where is taken: the kind of each tile, and bank and tile of
each package pin. Tile X<x>Y<y> is column x, row y, as nextpnr numbers them.
"""
import json
import re
import sys
import warnings
from pathlib import Path

warnings.simplefilter("ignore")
bundle, chip, device, *packages = sys.argv[1:]
lib = Path(bundle) / "gowin" / "lib"
sys.path.insert(0, str(lib))
from apycula import chipdb  # noqa: E402

db = chipdb.load_chipdb(str(lib / "apycula" / f"{chip}.msgpack.xz"))


def kind(bels):
    b = {re.sub(r"\d+$", "", x) for x in bels}
    if "LUT" in b:
        return "M" if any(x.startswith("RAM16") or x == "RAM" for x in b) or "RAM16" in bels else "L"
    if "BSRAM" in b:
        return "B"
    if "DSP" in b:
        return "D"
    if "BSRAM_AUX" in b:
        return "b"
    if "DSP_AUX" in b:
        return "d"
    if any(x.startswith("RPLL") or x.startswith("PLL") for x in b):
        return "P"
    if any(x.startswith("IOB") for x in b):
        return "I"
    if any(x.startswith("OSC") or x.startswith("CLKDIV") for x in b):
        return "C"
    return "."


def place(name):
    m = re.fullmatch(r"IO([LRTB])(\d+)([A-Z])", name)
    side, n, sub = m[1], int(m[2]) - 1, m[3]
    x, y = {"L": (0, n), "R": (db.cols - 1, n), "T": (n, 0), "B": (n, db.rows - 1)}[side]
    return f"X{x}Y{y}", sub


out = {
    "format": 1,
    "chip": chip,
    "source": "Project Apicula (MIT), read by tools/gowin-tiles.py",
    "cols": db.cols,
    "rows": db.rows,
    "map": ["".join(kind(db[r, c].bels) for c in range(db.cols)) for r in range(db.rows)],
    "packages": {},
}
for p in packages:
    theirs, ours = p.split("=")
    pins = {}
    for pin, v in db.pinout[device][theirs].items():
        io = v[0] if isinstance(v, (tuple, list)) else v
        if not re.fullmatch(r"IO[LRTB]\d+[A-Z]", io):
            continue
        tile, sub = place(io)
        pins[str(pin)] = [str(db.pin_bank[io]), tile, "IOB" + sub]
    out["packages"][ours] = dict(sorted(pins.items(), key=lambda x: (int(re.sub(r"\D", "", x[0]) or 0), x[0])))
text = json.dumps(out, indent=1)
text = re.sub(r"\[\s+(\"[^\"]*\"),\s+(\"[^\"]*\"),\s+(\"[^\"]*\")\s+\]", r"[\1, \2, \3]", text)
f = Path(__file__).resolve().parent.parent / "core" / "tiles" / f"{chip}.json"
f.write_text(text + "\n", encoding="utf-8", newline="\n")
print(f, len(text), {k: sum(r.count(k) for r in out["map"]) for k in "LMBDbdPIC."}, {k: len(v) for k, v in out["packages"].items()})
