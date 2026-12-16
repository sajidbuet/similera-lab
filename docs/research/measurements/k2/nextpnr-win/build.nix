# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Cross-builds nextpnr-himbaechel with the Xilinx micro-architecture for Windows (UCRT, MinGW-w64), from WSL:
#   nix build --impure --expr 'import ./build.nix {}' -L
# Needs a native bbasm (nextpnr's build-time tool) imported through BBA_IMPORT (nextpnr's cross-compile mechanism, CMakeLists.txt l. 268).
# The chip databases are not built here (HIMBAECHEL_XILINX_DEVICES empty): the existing chipdb-*.bin files are used as data.
{ src ? /nix/store/c3bbyy18q8ssy3xa6rljnrk3igkp5zv8-source
, prjxray ? /nix/store/lpvnfjnwvagyv9ccyv3xlgjmzxn91k67-source }:
let
  nixpkgs = builtins.getFlake "nixpkgs";
  host = import nixpkgs { system = "x86_64-linux"; };
  pkgs = host.pkgsCross.ucrt64;
  common = [
    "-DARCH=himbaechel" "-DHIMBAECHEL_UARCH=xilinx" "-DBUILD_GUI=OFF" "-DBUILD_PYTHON=OFF" "-DBUILD_TESTS=OFF"
    "-DHIMBAECHEL_PRJXRAY_DB=${prjxray}" "-DHIMBAECHEL_XILINX_DEVICES="
  ];
  bbasm = host.stdenv.mkDerivation {
    pname = "nextpnr-bbasm-native";
    version = "1.0.0";
    inherit src;
    nativeBuildInputs = [ host.cmake host.python3 ];
    buildInputs = [ host.boost host.eigen ];
    cmakeFlags = common ++ [ "-DCMAKE_BUILD_TYPE=Release" ];
    buildPhase = "make bbasm -j$NIX_BUILD_CORES";
    installPhase = ''
      mkdir -p $out
      cp bba/bbasm $out/bbasm
      sed "s#[^ \"]*/bba/bbasm#$out/bbasm#g" bba-export.cmake > $out/bba-export.cmake
    '';
  };
in
pkgs.stdenv.mkDerivation {
  pname = "nextpnr-himbaechel-xilinx-win";
  version = "1.0.0";
  inherit src;
  nativeBuildInputs = [ host.cmake host.python3 ];
  # bzip2, xz and zlib: Boost.Iostreams needs them at link time (log 2: cannot find -lbz2 -llzma -lz).
  buildInputs = [ pkgs.boost pkgs.windows.pthreads pkgs.bzip2 pkgs.xz pkgs.zlib pkgs.zstd ];
  # MinGW's default printf does not know %zu (log 2 warnings); the ANSI stdio layer does.
  env.NIX_CFLAGS_COMPILE = "-D__USE_MINGW_ANSI_STDIO=1";
  cmakeFlags = common ++ [
    "-DCMAKE_BUILD_TYPE=Release" "-DUSE_OPENMP=OFF"
    "-DUSE_IPO=OFF" # LTO links fail with MinGW (log 1: "plugin needed to handle lto object", duplicate boost::wrapexcept symbols)
    "-DBBA_IMPORT=${bbasm}/bba-export.cmake"
    "-DEigen3_DIR=${host.eigen}/share/eigen3/cmake"
  ];
}
