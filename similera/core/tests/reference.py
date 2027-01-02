# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
"""Compares the Nexys A7 builds of a similera-cli with the stored reference of 1.0.3 (docs/release/2.0.0-alpha-phases.md, "The gate").

    python core/tests/reference.py <similera-cli.exe> <bundle> [--write]

For each design: exit code, message numbers, every tool's command line, the synthesis script, the FASM file and the configuration data of the
bitstream (the .bit header holds date and time and is left out). --write stores the result as the new reference: only on purpose. Exit code 1 on a difference."""
import hashlib, json, re, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FIX = Path(__file__).resolve().parent / "fixtures"
REF = FIX / "reference" / "reference-1.0.3.json"
DESIGNS = {"led4": FIX / "led4", "mini-cpu": FIX / "mini-cpu", "blockram": FIX / "reference" / "blockram", "unknown-module": FIX / "reference" / "unknown-module"}
sha = lambda b: hashlib.sha256(b).hexdigest()

def bit_data(b):
    """The configuration data of a .bit file: after the fields a to d comes `e` with a 32-bit length."""
    p = 13
    while b[p:p + 1] != b"e":
        p += 3 + int.from_bytes(b[p + 1:p + 3], "big")
    n = int.from_bytes(b[p + 1:p + 5], "big"); d = b[p + 5:p + 5 + n]
    if len(d) != n: raise ValueError("the .bit file is cut off")
    return d

def fasm_lines(b):
    """The FASM without its comments, which hold the path of the project folder."""
    return b"\n".join(l for l in (x.split(b"#")[0].strip() for x in b.splitlines()) if l)

def run(cli, bundle, src):
    work = Path(tempfile.mkdtemp(prefix="similera-ref-")).resolve()
    try:
        p = work / "p"; p.mkdir()
        for f in src.iterdir():
            if f.is_file(): shutil.copy(f, p)
        r = subprocess.run([str(cli), "build", str(p), "--bundle", str(bundle)], capture_output=True, stdin=subprocess.DEVNULL, timeout=600)
        out = (r.stdout + r.stderr).decode("utf-8", "replace")
        def mask(s):
            for a, m in ((p, "<PROJECT>"), (bundle, "<BUNDLE>")):
                s = s.replace(str(a), m).replace(str(a).replace("\\", "/"), m)
            return s.replace("\r\n", "\n")
        res = {"exit": r.returncode, "messages": sorted(set(re.findall(r"\b[A-Z][A-Z0-9]{1,5}-\d{3}\b", out)))}
        runs = sorted((p / "runs").glob("*/commands.jsonl"))
        res["commands"] = [[c["tool"]] + [mask(a) for a in c["args"]] for l in (runs[-1].read_text("utf-8-sig").splitlines() if runs else []) if l.strip() for c in [json.loads(l)]]
        ys = p / "build" / "synth.ys"
        res["synth_script"] = mask(ys.read_text("utf-8")) if ys.is_file() else None
        for key, pat, f in (("fasm_sha256", "*.fasm", fasm_lines), ("config_sha256", "*.bit", bit_data)):
            fs = list((p / "build").glob(pat)); res[key] = sha(f(fs[0].read_bytes())) if len(fs) == 1 else None
        return res, out
    finally:
        shutil.rmtree(work, ignore_errors=True)

def main():
    a = [x for x in sys.argv[1:] if x != "--write"]
    if len(a) != 2: sys.exit(__doc__)
    cli, bundle = Path(a[0]).resolve(), Path(a[1]).resolve()
    got, logs = {}, {}
    with ThreadPoolExecutor(2) as ex:                 # two at a time: place and route needs much memory
        jobs = {n: ex.submit(run, cli, bundle, d) for n, d in DESIGNS.items()}
    for n, j in jobs.items():
        got[n], logs[n] = j.result()
        print(f"{n}: exit {got[n]['exit']}, {len(got[n]['commands'])} commands, config {str(got[n]['config_sha256'])[:12]}")
    if "--write" in sys.argv:
        REF.write_text(json.dumps(got, indent=1) + "\n", "utf-8", newline="\n"); print("written:", REF); return
    want = json.loads(REF.read_text("utf-8")); bad = 0
    for n in DESIGNS:
        for k in want[n]:
            if got[n].get(k) != want[n][k]:
                bad += 1; print(f"DIFFERENT {n} {k}\n  1.0.3: {str(want[n][k])[:600]}\n  now:   {str(got[n].get(k))[:600]}")
        if any(got[n].get(k) != want[n][k] for k in want[n]): print("  last output lines:\n    " + "\n    ".join(logs[n].splitlines()[-8:]))
    print("equal to 1.0.3" if not bad else f"{bad} difference(s)"); sys.exit(1 if bad else 0)

main()
