#!/bin/sh
# Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
# Builds the place-and-route program for Gowin chips (nextpnr-himbaechel) and its chip database on Windows with MinGW-w64, from Git Bash:
#   sh similera/tools/build-nextpnr-gowin.sh <work folder> <folder with boost/ and eigen/>
# Needs git, cmake, ninja, g++ (WinLibs GCC 16.2.0, UCRT) and Python 3 on PATH. The Xilinx nextpnr is a separate build and is not touched.
# Result: <work>/out/nextpnr-himbaechel.exe (no DLL but Windows' own), <work>/out/chipdb-<chip>.bin (Tang Nano 9K, 20K, 4K, 1K), <work>/dl (the checked downloads).
# Then: python similera/tools/gowin-bundle.py <work> <bundle>
set -eu
REV=f7f1c87750cd6a39589b60906793ab1aebf2299c   # nextpnr-0.11.1-53-gf7f1c877, the revision tested in phase 4
W=$(cygpath -m "$1"); D=$(cygpath -m "$2"); HERE=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$W/src" "$W/dl" "$W/out"
if [ ! -d "$W/src/nextpnr" ]; then
  git -c core.autocrlf=false clone -q --filter=blob:none https://github.com/YosysHQ/nextpnr.git "$W/src/nextpnr"
fi
cd "$W/src/nextpnr"; git config core.autocrlf false; git checkout -q $REV; git -c core.autocrlf=false submodule update -q --init --recursive
[ "$(git rev-parse HEAD)" = $REV ]
python "$HERE/gowin-bundle.py" --download "$W"
[ -d "$W/venv" ] || python -m venv "$W/venv"
PY="$W/venv/Scripts/python.exe"
"$PY" -m pip install -q --disable-pip-version-check --no-index --no-deps --find-links "$W/dl" apycula==0.34 attrs==26.1.0 cattrs==26.2.1 typing_extensions==4.16.0
"$PY" -m pip install -q --disable-pip-version-check --only-binary :all: --no-deps msgpack==1.2.3
# USE_IPO=OFF: with link-time optimisation GCC 16.2 cannot link Boost's exception classes. PYTHONHASHSEED: the generator's order, so its file, depends on it
export PYTHONHASHSEED=0
cmake -G Ninja -S "$W/src/nextpnr" -B "$W/build" -DCMAKE_BUILD_TYPE=Release -DARCH=himbaechel -DHIMBAECHEL_UARCH=gowin -DHIMBAECHEL_GOWIN_DEVICES=GW1N-9C \
  -DEXTERNAL_CHIPDB=ON -DBUILD_GUI=OFF -DBUILD_PYTHON=OFF -DBUILD_RUST=OFF -DBUILD_TESTS=OFF -DUSE_OPENMP=OFF -DUSE_IPO=OFF \
  -DCMAKE_CXX_FLAGS="-D__USE_MINGW_ANSI_STDIO=1 -DEIGEN_MPL2_ONLY" -DCMAKE_EXE_LINKER_FLAGS="-static -s" \
  -DBoost_ROOT="$D/boost" -DBoost_USE_STATIC_LIBS=ON -DEigen3_DIR="$D/eigen/share/eigen3/cmake" -DPython3_EXECUTABLE="$PY" -Dapycula_Python3_EXECUTABLE="$PY"
ninja -C "$W/build" -j "${JOBS:-8}" nextpnr-himbaechel bbasm
# the generator writes CR LF on Windows; bbasm would take the CR into the names
for C in GW1N-9C GW2A-18C GW1NS-4 GW1NZ-1; do
  "$PY" -W ignore "$W/src/nextpnr/himbaechel/uarch/gowin/gowin_arch_gen.py" -d $C -o "$W/build/$C.crlf.bba"
  tr -d '\r' < "$W/build/$C.crlf.bba" > "$W/build/$C.bba"
  "$W/build/bba/bbasm.exe" --l "$W/build/$C.bba" "$W/out/chipdb-$C.bin"
done
cp "$W/build/nextpnr-himbaechel.exe" "$W/out/"
cp "$W/src/nextpnr/COPYING" "$W/out/LICENSE.nextpnr-gowin"
"$W/out/nextpnr-himbaechel.exe" --version
if objdump -p "$W/out/nextpnr-himbaechel.exe" | grep "DLL Name" | grep -viE "api-ms-win|KERNEL32|SHELL32|ADVAPI32|msvcrt|ucrtbase"; then echo "unexpected DLL" >&2; exit 1; fi
sha256sum "$W/out/"*
