#!/usr/bin/env python3
# Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
"""Puts SIMILERA's own build of the Gowin tools into a tool bundle, as `<bundle>/gowin` and `<bundle>/data/chipdb`.

    python tools/gowin-bundle.py --download <work>     fetch the packages below into <work>/dl and check their SHA-256
    python tools/gowin-bundle.py <work> <bundle>       assemble (after tools/build-nextpnr-gowin.sh <work> ...)

Contents: nextpnr-himbaechel.exe (own build), python3.exe with the parts of Python's embeddable package that `gowin_pack` needs, Apicula with the
packages it imports (as published on PyPI, unchanged), and the licence texts. An existing
`<bundle>/gowin` made by this script is replaced; any other folder of that name is refused.
"""
import hashlib, os, shutil, sys, urllib.request, zipfile
from pathlib import Path

PYPI = "https://files.pythonhosted.org/packages/"
PYTHON = "python-3.13.17-embed-amd64.zip"
FILES = {  # name: (address, SHA-256 as published by python.org / PyPI, read 2026-12-30)
    PYTHON: ("https://www.python.org/ftp/python/3.13.17/" + PYTHON, "9e35319bffedab8b36ad44d8f377cb4f1733bcec257a0b6d04d94f01486ddb38"),
    "apycula-0.34-py3-none-any.whl": (PYPI + "dc/6b/91d82681e10a58425fa9043ffc3dfeb8fd69c121071e6d4820f805d62ac3/apycula-0.34-py3-none-any.whl", "24f07235a126bc7a24909d938863c10139344967aefbb1fdc686db61fe646384"),
    "msgpack-1.2.3-cp313-cp313-win_amd64.whl": (PYPI + "51/06/c3def9bc4db283103c5901b302ee2a4305cb1e69729244f94d9bd8f8e8e7/msgpack-1.2.3-cp313-cp313-win_amd64.whl", "bb89b5dc30469c84bbf8684826eb851d82412ca95690e111b9ac5e8fb343961a"),
    "attrs-26.1.0-py3-none-any.whl": (PYPI + "64/b4/17d4b0b2a2dc85a6df63d1157e028ed19f90d4cd97c36717afef2bc2f395/attrs-26.1.0-py3-none-any.whl", "c647aa4a12dfbad9333ca4e71fe62ddc36f4e63b2d260a37a8b83d2f043ac309"),
    "cattrs-26.2.1-py3-none-any.whl": (PYPI + "e8/cf/22794a399d99480486120e26e879ef008e21f5e85274c2ed591d568bb326/cattrs-26.2.1-py3-none-any.whl", "a12aaa3453dc8f633a815293179f08b7421ed18d2575c459c3c736f840beac24"),
    "typing_extensions-4.16.0-py3-none-any.whl": (PYPI + "49/d3/b8441a820a491ddfc024b0b0cf0393375b75ea13866d9c66727e54c2fc80/typing_extensions-4.16.0-py3-none-any.whl", "481caa481374e813c1b176ada14e97f1f67a4539ce9cfeb3f350d78d6370c2e8"),
}
# of the embeddable package: only what gowin_pack and its packages import (typing_extensions wants _socket); no SSL, no database
PY_FILES = {"python.exe": "python3.exe", "python313.dll": None, "vcruntime140.dll": None, "python313.zip": None, "_lzma.pyd": None, "unicodedata.pyd": None, "_socket.pyd": None, "LICENSE.txt": "LICENSE.python"}
FAMILIES = ["GW1N-9C", "GW2A-18C", "GW1NS-4", "GW1NZ-1"]  # Tang Nano 9K, 20K, 4K, 1K
MARKS = ("made-by-gowin-bundle.txt",)


def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def checked(work, name):
    p = work / "dl" / name
    if not p.is_file():
        sys.exit(f"{p} is missing: run with --download first")
    if sha(p) != FILES[name][1]:
        sys.exit(f"{p}: SHA-256 {sha(p)} is not the recorded one")
    return p


def download(work):
    (work / "dl").mkdir(parents=True, exist_ok=True)
    for name, (url, _) in FILES.items():
        p = work / "dl" / name
        if not p.is_file():
            with urllib.request.urlopen(url, timeout=120) as r:
                p.write_bytes(r.read())
        checked(work, name)
        print("ok", name)


def unpack(zip_path, dest, want):
    """Extracts the entries for which `want(name)` gives a new relative name."""
    with zipfile.ZipFile(zip_path) as z:
        for i in z.infolist():
            to = None if i.is_dir() else want(i.filename)
            if to:
                p = (dest / to).resolve()
                if not p.is_relative_to(dest.resolve()):
                    sys.exit(f"{zip_path}: unsafe path {i.filename}")
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(z.read(i))


def assemble(work, bundle):
    out = work / "out"
    for f in ["nextpnr-himbaechel.exe", "LICENSE.nextpnr-gowin", *(f"chipdb-{x}.bin" for x in FAMILIES)]:
        if not (out / f).is_file():
            sys.exit(f"{out / f} is missing: run tools/build-nextpnr-gowin.sh first")
    g = bundle / "gowin"
    if g.exists():
        if not any((g / m).is_file() for m in MARKS):
            sys.exit(f"{g} exists and was not made by this script: not touched")
        shutil.rmtree(g)
    lic = g / "LICENSES"
    lic.mkdir(parents=True)
    unpack(checked(work, PYTHON), g, lambda n: None if n not in PY_FILES else "LICENSES/LICENSE.python" if n == "LICENSE.txt" else PY_FILES[n] or n)
    (g / "python313._pth").write_text("python313.zip\n.\nlib\n", newline="\n")

    def of_wheel(n):
        top, _, rest = n.partition("/")
        if top.endswith(".dist-info"):
            base = rest.rsplit("/", 1)[-1]
            return f"LICENSES/LICENSE.{top.split('-')[0].lower()}" + ("" if base.upper().startswith(("LICENSE", "COPYING")) and base.count(".") == 0 else "." + base) if "license" in rest.lower() or "copying" in rest.lower() else None
        if top == "apycula" and n.endswith(".msgpack.xz"):
            return "lib/" + n if n.split("/")[-1].removesuffix(".msgpack.xz") in FAMILIES else None
        return "lib/" + n if n.endswith((".py", ".pyd")) else None
    for name in FILES:
        if name.endswith(".whl"):
            unpack(checked(work, name), g, of_wheel)
    (g / "gowin_pack.py").write_text("import sys\nfrom apycula.gowin_pack import main\nsys.exit(main())\n", newline="\n")
    shutil.copy2(out / "nextpnr-himbaechel.exe", g)
    shutil.copy2(out / "LICENSE.nextpnr-gowin", lic / "LICENSE.nextpnr")
    db = bundle / "data" / "chipdb"
    db.mkdir(parents=True, exist_ok=True)
    for x in FAMILIES:
        p = db / f"chipdb-{x}.bin"
        p.unlink(missing_ok=True)  # it may be a hard link to another bundle's file
        shutil.copy2(out / p.name, p)
    (g / MARKS[0]).write_text("SIMILERA's own build of the Gowin tools (similera/tools/build-nextpnr-gowin.sh, gowin-bundle.py).\n" + "".join(f"{h}  {n}\n" for n, (_, h) in FILES.items()), newline="\n")
    fs = [p for p in g.rglob("*") if p.is_file()]
    print(f"{g}: {len(fs)} files, {sum(p.stat().st_size for p in fs) / 1e6:.1f} MB")
    for p in sorted(fs, key=lambda p: -p.stat().st_size)[:8]:
        print(f"  {p.stat().st_size:>10} {p.relative_to(g).as_posix()}")
    for x in ["gowin/nextpnr-himbaechel.exe", *(f"data/chipdb/chipdb-{f}.bin" for f in FAMILIES)]:
        print(sha(bundle / x), (bundle / x).stat().st_size, x)


if len(sys.argv) != 3:
    sys.exit(__doc__)
if sys.argv[1] == "--download":
    download(Path(sys.argv[2]))
else:
    if not (Path(sys.argv[2]) / "oss" / "bin" / "yosys.exe").is_file():
        sys.exit(f"{sys.argv[2]} is not a SIMILERA tool bundle (no oss/bin/yosys.exe)")
    assemble(Path(sys.argv[1]), Path(sys.argv[2]))
