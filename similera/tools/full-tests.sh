#!/bin/sh
# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# The desktop tests WITH the real tools (docs/release/2.0.0-alpha-phases.md, "The gate"). Git Bash:
#   SIMILERA_BUNDLE='F:\similera-tools-1.0.3' sh similera/tools/full-tests.sh <log folder>
# Heavy programs run one at a time: several Verilator builds at once ran a 32 GB PC out of memory (2026-12-29). `demos` runs one test at a time.
# Prints: passed / failed / ignored, and every test that skipped itself for want of a tool or data. Exit code 1 when a program failed.
[ -n "$SIMILERA_BUNDLE" ] || { echo "SIMILERA_BUNDLE is not set: tests that need the tools would pass without running"; exit 2; }
L=${1:?log folder}; mkdir -p "$L" && rm -f "$L"/t-*.log && L=$(cd "$L" && pwd)
cd "$(dirname "$0")/.." || exit 2
cargo test --workspace --release --no-run --message-format=json 2>"$L/t-build.log" >"$L/build.json" || { echo "the tests did not build: $L/t-build.log"; exit 2; }
python -c "
import sys, json, os
out = set()
for l in sys.stdin:
    try: m = json.loads(l)
    except ValueError: continue
    if m.get('reason') == 'compiler-artifact' and m.get('executable') and m['profile']['test']: out.add((os.path.dirname(m['manifest_path']), m['executable'], m['target']['name']))
sys.stdout.reconfigure(newline='\n')
for x in sorted(out): print('|'.join(x))" < "$L/build.json" > "$L/list.txt"
[ -s "$L/list.txt" ] || { echo "the tests did not build: $L/t-build.log"; exit 2; }
rm -f "$L/bad"
run_one() {  # folder, program, name
  th=4; [ "$3" = demos ] && th=1
  t0=$(date +%s); (cd "$1" && RUST_TEST_THREADS=$th "$2" --show-output) > "$L/t-1-$3-$(basename "$2" .exe | tail -c 6).log" 2>&1 < /dev/null || { echo "$3" >> "$L/bad"; echo "FAILED: $3"; }
  echo "$(($(date +%s) - t0)) s $3" >> "$L/times.txt"
}
lane() { while IFS='|' read -r d e n; do run_one "$d" "$e" "$n"; done; }
# Two lanes: the programs that build Verilator simulations or run place and route, one after the other; all others beside them, one after the other
HEAVY='[|](demos|eth|qspi|similera_core|mini_cpu|clock_field|sd_card|xadc|parts_snapshot|gs3_delay|simsch_sim|packs_gs13|pack_resolver)$'
rm -f "$L/times.txt"
grep -E "$HEAVY" "$L/list.txt" | lane & grep -vE "$HEAVY" "$L/list.txt" | lane & wait
bad=0; [ -f "$L/bad" ] && bad=1
cat "$L"/t-[0-9]*.log | grep -a '^test result' | awk '{p+=$4;f+=$6;i+=$8} END{print p" passed, "f" failed, "i" ignored"}'
echo "skipped for want of tools or data:"; cat "$L"/t-[0-9]*.log | grep -aE '^ *skipped' | sort | uniq -c
exit $bad
