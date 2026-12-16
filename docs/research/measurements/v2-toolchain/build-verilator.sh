#!/usr/bin/env bash
# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Verilator v5.054 for SIMILERA (author 2026-12-09: Artistic-2.0, own build of a tagged release, natively in MSYS2). Run in an MSYS2 UCRT64
# shell (packages: base-devel autoconf flex bison perl python help2man mingw-w64-ucrt-x86_64-gcc). As run on 2026-12-09:
#   MSYSTEM=UCRT64 CHERE_INVOKING=1 bash -lc 'bash build-verilator.sh /c/Research/similera-toolchain'
# Result: <root>/install/verilator-5.054 (bin/verilator_bin.exe linked -static: Windows system DLLs only; share/verilator). A bundle takes
# bin/verilator_bin.exe and share/ (24.3 MB), not the *_dbg.exe files.
set -euo pipefail
root=${1:?toolchain folder}
src=$root/src/verilator-v5.054
mkdir -p "$src" "$root/install"
cd "$src"
curl -sSL -o v5.054.tar.gz https://github.com/verilator/verilator/archive/refs/tags/v5.054.tar.gz
echo "18658731b46922ef660bcb650be0aa503d751e5c17eb9d4644fdfabb11835198  v5.054.tar.gz" | sha256sum -c -
tar xzf v5.054.tar.gz
cd verilator-5.054
autoconf
./configure --prefix="$root/install/verilator-5.054" LDFLAGS=-static
make -j8
make install
