# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Report 69: write an XDC for a top whose ports have the board pack's names (the Nexys A7 master XDC's names: SW[0], BTNC, LED16_R, VGA_R[0] ...).
# usage: python make_xdc.py <board.json> <out.xdc> <title> PORT [PORT ...]   (a port may be a range: SW[15:0], JA[4:1])
# Pins and I/O standards come from the board pack's resources; PS/2 and I2C lines get pull-ups; the clock gets its period.
import json, re, sys

def main():
    pack, out, title, ports = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    res = {r["port"]: r for r in json.load(open(pack, encoding="utf-8"))["resources"]}
    # a port may name a different resource: JA[3:0]=JA[4:1] (SIMILERA reads a vector [4:1] as [3:0], so the top uses 0-based vectors)
    def expand(p):
        m = re.fullmatch(r"(\w+)\[(\d+):(\d+)\]", p)
        if not m: return [p]
        a, b = int(m.group(2)), int(m.group(3))
        return [f"{m.group(1)}[{i}]" for i in range(min(a, b), max(a, b) + 1)]
    names = []
    for p in ports:
        top, _, rname = p.partition("=")
        t, r = expand(top), expand(rname or top)
        if len(t) != len(r): sys.exit(f"{p}: widths differ")
        names += list(zip(t, r))
    lines = ["# Copyright (c) 2026 Sajid Muhaimin Choudhury.", f"# {title}", "# Written by tools/make_xdc.py from the board pack (boards/nexys_a7_100/board.json)."]
    for n, rn in names:
        r = res.get(rn)
        if r is None:
            sys.exit(f"no resource named {rn} in {pack}")
        q = "{" + n + "}" if "[" in n else n
        lines.append(f"set_property PACKAGE_PIN {r['pin']} [get_ports {q}]")
        lines.append(f"set_property IOSTANDARD {r.get('std', 'LVCMOS33')} [get_ports {q}]")
        if rn in ("PS2_CLK", "PS2_DATA", "TMP_SDA", "TMP_SCL"):
            lines.append(f"set_property PULLUP true [get_ports {q}]")
        if n == "CLK100MHZ":
            lines.append("create_clock -period 10.000 [get_ports CLK100MHZ]")
    open(out, "w", newline="\n").write("\n".join(lines) + "\n")
    print(f"{out}: {len(names)} ports")

if __name__ == "__main__":
    main()
