"""Minimal stand-in for gperf for Icarus' lexor_keyword.gperf files (no gperf binary available).
Emits C++ with class <class-name> and static <lookup>(const char*, size_t) doing a binary search
over the sorted keyword table. Same interface as gperf's -t --language=C++ output.
Usage: python -I gperf_sub.py in.gperf out.cc [lookup_name]
"""
import re, sys

src, dst = sys.argv[1], sys.argv[2]
lookup = sys.argv[3] if len(sys.argv) > 3 else "check_identifier"
text = open(src, encoding="utf-8").read().replace("\r\n", "\n")
head, body, tail = text.split("\n%%\n", 2)
cls = re.search(r"%define class-name (\w+)", head).group(1)
m = re.search(r"%\{\n(.*?)\n%\}\n", head, re.S)
pre = m.group(1) if m else ""
struct = re.search(r"^(struct .*?;\s*\};?)\s*$", head[m.end() if m else 0:], re.M | re.S).group(1)
sname = re.match(r"struct\s+(\w+)", struct).group(1)
rows = []
for line in body.split("\n"):
    s = line.strip()
    if not s or s.startswith("#"):
        continue
    parts = [p.strip() for p in s.split(",", 1)]
    rows.append((parts[0], parts[1]))
rows.sort(key=lambda r: r[0].encode())
out = [pre, struct, "",
       f"class {cls} {{ public: static const struct {sname} *{lookup}(const char*str, size_t len); }};",
       f"static const struct {sname} wordlist_sorted[] = {{"]
out += [f'  {{"{k}", {v}}},' for k, v in rows]
out += ["};",
        f"const struct {sname} *{cls}::{lookup}(const char*str, size_t len)",
        "{",
        f"  size_t lo = 0, hi = sizeof(wordlist_sorted)/sizeof(wordlist_sorted[0]);",
        "  while (lo < hi) {",
        "    size_t mid = (lo + hi) / 2;",
        "    const char *k = wordlist_sorted[mid].name;",
        "    int c = strncmp(str, k, len);",
        "    if (c == 0) c = (k[len] == 0) ? 0 : -1;",
        "    if (c == 0) return &wordlist_sorted[mid];",
        "    if (c < 0) hi = mid; else lo = mid + 1;",
        "  }",
        "  return 0;",
        "}",
        tail]
open(dst, "w", encoding="utf-8", newline="\n").write("\n".join(out))
print(f"{dst}: {len(rows)} keywords")
