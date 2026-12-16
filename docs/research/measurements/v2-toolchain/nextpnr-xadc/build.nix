# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# nextpnr-himbaechel (Xilinx) for Windows with openXC7's XADC support (author 2026-12-09: "fetch and build"): the K2 recipe
# (C:\Research\similera\docs\research\measurements\k2\nextpnr-win\build.nix: native bbasm through BBA_IMPORT, MinGW UCRT cross build, IPO and
# OpenMP off, ANSI stdio) on pinned sources:
#   nextpnr        openXC7/nextpnr main e3000d059ddbc3a8dbeadbeb6bff7d676e3a0a88 (with submodules: nextpnr-xilinx-meta has site_type_XADC.json)
#                  -- contains #250 "xilinx: XADC" and #279
#   prjxray-db     openXC7/prjxray-db master 837a9631e18f0ee28bd90036653787da19308bfb (contains #52: MONITOR_BOT segbits)
#   nixpkgs        81aaf405385a4a2b475fa9983647adf5e057f87b (the registry's nixpkgs-unstable on 2026-12-09)
# From WSL:  nix build --impure -f build.nix win -o result-win   and   nix build --impure -f build.nix bbasm -o result-bbasm
# The chip databases are made afterwards by tools/regenerate-chipdb.sh with NEXTPNR_SRC, XRAY_DB and BBASM from here (`nix eval`).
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
    cmakeFlags = common ++ [
      "-DCMAKE_BUILD_TYPE=Release" "-DUSE_OPENMP=OFF" "-DUSE_IPO=OFF"
      "-DBBA_IMPORT=${bbasm}/bba-export.cmake"
      "-DEigen3_DIR=${host.eigen}/share/eigen3/cmake"
    ];
  };
in { inherit win bbasm src prjxray; }
