#!/bin/bash
# Run in MSYS2 bash (scoop msys2, user install). Generates configure and configures Icarus for wasm32-wasip1.
# B = build tree (pristine source + scripts/icarus-wasi.patch applied).
set -e
export PATH=$PATH:/c/Users/Sajid/scoop/apps/mingw/current/bin   # build-machine gcc (configure wants CC_FOR_BUILD)
export CC_FOR_BUILD=gcc CXX_FOR_BUILD=g++
R=/c/Research/similera-icarus-wasm
SDK=$R/tools/wasi-sdk-35.0-x86_64-windows
B=${B:-$R/build/iverilog}
cd $B
autoconf -f
# no gperf on this PC: the keyword tables are made by scripts/gperf_sub.py (sorted table + binary search)
/c/Users/Sajid/miniconda3/python.exe -I $R/scripts/gperf_sub.py lexor_keyword.gperf lexor_keyword.cc
export CC="$SDK/bin/clang.exe --target=wasm32-wasip1 --sysroot=$SDK/share/wasi-sysroot"
export CXX="$SDK/bin/clang++.exe --target=wasm32-wasip1 --sysroot=$SDK/share/wasi-sysroot"
export AR="$SDK/bin/llvm-ar.exe"
export RANLIB="$SDK/bin/llvm-ranlib.exe"
export STRIP="$SDK/bin/llvm-strip.exe"
export CFLAGS="-O2 -D_WASI_EMULATED_SIGNAL -D_WASI_EMULATED_PROCESS_CLOCKS -D_WASI_EMULATED_MMAN -D_WASI_EMULATED_GETPID"
export CXXFLAGS="$CFLAGS -fno-exceptions"
export LDFLAGS="-lwasi-emulated-signal -lwasi-emulated-process-clocks -lwasi-emulated-mman -lwasi-emulated-getpid"
./configure --host=wasm32-wasip1 --build=x86_64-pc-msys --prefix=/ivl \
  --disable-libvvp --disable-libveriuser \
  ac_cv_header_dlfcn_h=no ac_cv_lib_dl_dlopen=no ac_cv_func_dlopen=no \
  ac_cv_lib_readline_readline=no ac_cv_header_readline_readline_h=no \
  ac_cv_lib_history_add_history=no ac_cv_header_zlib_h=no ac_cv_lib_z_gzwrite=no ac_cv_lib_bz2_BZ2_bzdopen=no \
  ac_cv_lib_pthread_pthread_create=no
# WASI's struct rusage has only the times; vvp's -v statistics use the other fields
sed -i 's/^# define HAVE_SYS_RESOURCE_H 1/\/* HAVE_SYS_RESOURCE_H undefined for WASI *\//' vvp/config.h
# vvp/tables.cc is made by a build-machine program; Icarus' rule passes the wasm LDFLAGS to gcc, so make it here
(cd vvp && gcc -I. -I.. -DHAVE_CONFIG_H -o draw_tt.exe draw_tt.c && ./draw_tt.exe > tables.cc && rm draw_tt.exe)
