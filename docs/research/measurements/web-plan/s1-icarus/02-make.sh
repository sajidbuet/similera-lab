#!/bin/bash
# Build the object files with Icarus' own Makefiles (MSYS2 bash). The shared-library link steps
# (.vpi, vvp.tgt, libvvp) fail or are unused for wasm; scripts/03-link.sh does the final static links.
R=/c/Research/similera-icarus-wasm
B=${B:-$R/build/iverilog}
export PATH=$PATH:/c/Users/Sajid/scoop/apps/mingw/current/bin
cd $B
for d in . ivlpp vvp vpi tgt-vvp; do
  echo "=== make in $d"
  (cd $d && make -k -j8 "$@" 2>&1 | grep -E "error|Error|undefined" | grep -v "R_WASM_MEMORY_ADDR" | head -20)
done
