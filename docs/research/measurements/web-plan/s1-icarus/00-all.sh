#!/bin/bash
# Full rebuild from the Icarus source archive shipped in the SIMILERA bundle. MSYS2 bash.
#   bash scripts/00-all.sh <name>   -> build/<name> and out-<name>/
set -e
R=/c/Research/similera-icarus-wasm
N=${1:-repro}
export B=$R/build/$N OUT=$R/out-$N
rm -rf $B $OUT; mkdir -p $B
tar -xzf /c/Users/Sajid/AppData/Local/Programs/similera-lab/SOURCES/iverilog-633cc63a1a8f.tar.gz -C $B --strip-components=1
cd $B && patch -p1 < $R/scripts/icarus-wasi.patch
bash $R/scripts/01-configure.sh > $R/build/$N-configure.log 2>&1
bash $R/scripts/02-make.sh
bash $R/scripts/03-link.sh
mkdir -p $OUT/stripped
for m in ivlpp ivl vvp; do $R/tools/wasi-sdk-35.0-x86_64-windows/bin/llvm-strip.exe -o $OUT/stripped/$m.wasm $OUT/$m.wasm; done
ls -la $OUT $OUT/stripped
