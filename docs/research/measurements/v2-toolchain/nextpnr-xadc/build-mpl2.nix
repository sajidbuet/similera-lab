# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# Licence proof for NOTICES.md section 5 item 3 (2026-12-16): build.nix in this folder, unchanged except that the Windows build adds
# -DEIGEN_MPL2_ONLY to the C++ flags (Eigen then stops with "#error Including non-MPL2 code in EIGEN_MPL2_ONLY mode" if any LGPL header
# is reached) and builds with VERBOSE=1 so the log shows the flag on every compile line. Evidence:
# docs/research/measurements/licence/eigen-mpl2-proof-2026-12-16.md
# From WSL, offline:  nix build --impure --offline --option substitute false -f build-mpl2.nix win -o result-win-mpl2
let
  nixpkgs = builtins.getFlake "github:NixOS/nixpkgs/81aaf405385a4a2b475fa9983647adf5e057f87b";
  src = builtins.fetchGit { url = "https://github.com/openXC7/nextpnr"; ref = "main"; rev = "e3000d059ddbc3a8dbeadbeb6bff7d676e3a0a88"; submodules = true; shallow = true; };
  prjxray = builtins.fetchGit { url = "https://github.com/openXC7/prjxray-db"; ref = "master"; rev = "837a9631e18f0ee28bd90036653787da19308bfb"; shallow = true; };
  host = import nixpkgs { system = "x86_64-linux"; };
  pkgs = host.pkgsCross.ucrt64;
  common = [
    "-DARCH=himbaechel" "-DHIMBAECHEL_UARCH=xilinx" "-DBUILD_GUI=OFF" "-DBUILD_PYTHON=OFF" "-DBUILD_TESTS=OFF"
    "-DHIMBAECHEL_PRJXRAY_DB=${prjxray}" "-DHIMBAECHEL_XILINX_DEVICES="
  ];
  bbasm = host.stdenv.mkDerivation {
    pname = "nextpnr-bbasm-native";
    version = "main-e3000d0";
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
  win = pkgs.stdenv.mkDerivation {
    pname = "nextpnr-himbaechel-xilinx-win";
    version = "main-e3000d0";
    inherit src;
    nativeBuildInputs = [ host.cmake host.python3 ];
    buildInputs = [ pkgs.boost pkgs.windows.pthreads pkgs.bzip2 pkgs.xz pkgs.zlib pkgs.zstd ];
    env.NIX_CFLAGS_COMPILE = "-D__USE_MINGW_ANSI_STDIO=1";
    makeFlags = [ "VERBOSE=1" ];
    cmakeFlags = common ++ [
      "-DCMAKE_BUILD_TYPE=Release" "-DUSE_OPENMP=OFF" "-DUSE_IPO=OFF"
      "-DBBA_IMPORT=${bbasm}/bba-export.cmake"
      "-DEigen3_DIR=${host.eigen}/share/eigen3/cmake"
      "-DCMAKE_CXX_FLAGS=-DEIGEN_MPL2_ONLY"
    ];
  };
in { inherit win bbasm src prjxray; }
