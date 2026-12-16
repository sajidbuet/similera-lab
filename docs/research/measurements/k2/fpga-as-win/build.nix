# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# nix build --impure --expr 'import ./build.nix {}' (run in WSL, in this folder). Cross-builds fpga-as for Windows (UCRT, MinGW-w64).
{ upstream ? /nix/store/h5vsa4lwrn7xzf6xp4xpacirb0r03q7m-6fmm67r7w69ix3w4qnhybvdbflahsgx8-source }:
let
  nixpkgs = builtins.getFlake "nixpkgs";
  host = import nixpkgs { system = "x86_64-linux"; };
  pkgs = host.pkgsCross.ucrt64;
  # nixpkgs' Abseil does not build for MinGW as is (log 1): it needs pthread.h (winpthreads) and O_NONBLOCK (not defined by MinGW; only
  # used by cctz to read zoneinfo files, which Windows does not have). Tests and test helpers are switched off.
  abseil = pkgs.abseil-cpp.overrideAttrs (old: {
    buildInputs = (old.buildInputs or [ ]) ++ [ pkgs.windows.pthreads ];
    cmakeFlags = (old.cmakeFlags or [ ]) ++ [ "-DABSL_BUILD_TESTING=OFF" "-DABSL_BUILD_TEST_HELPERS=OFF" "-DABSL_USE_EXTERNAL_GOOGLETEST=OFF" "-DABSL_FIND_GOOGLETEST=OFF" ];
    env = (old.env or { }) // { NIX_CFLAGS_COMPILE = "-DO_NONBLOCK=0"; };
    doCheck = false;
    outputs = [ "out" "dev" ]; # no "testing" output: test helpers are not built
    postInstall = ""; # nixpkgs' hook edits the test-helper pkg-config files, which are not built here
  });
  # Upstream source with the Windows fixes applied by sed (upstream tree is not modified): on Windows std::filesystem::path holds wchar_t,
  # so std::string(path) does not compile; path.string() is the portable form.
  patched = host.runCommand "fpga-as-src-patched" { } ''
    cp -r ${upstream} $out
    chmod -R u+w $out
    sed -i 's/std::string_view(std::string(path))/std::string_view(path.string())/' $out/fpga/memory-mapped-file.h
    sed -i 's/const std::string filename = path.filename();/const std::string filename = path.filename().string();/' $out/fpga/database.cc
    sed -i 's/const std::filesystem::path &path = std::string(it->path());/const std::filesystem::path path = it->path();/' $out/fpga/database.cc
    cp ${./win-shim.h} $out/fpga/win-shim.h
    sed -i 's|#include "fpga/xilinx/bitstream.h"|#include "fpga/xilinx/bitstream.h"\n#include "fpga/win-shim.h"|' $out/fpga/assembler.cc
  '';
in
pkgs.stdenv.mkDerivation {
  pname = "fpga-as-win";
  version = "0.0.1";
  src = ./.;
  nativeBuildInputs = [ host.cmake ];
  buildInputs = [ abseil pkgs.windows.pthreads ];
  # RapidJSON is header-only; nixpkgs marks it unavailable for Windows, so the Linux copy of the headers is used.
  cmakeFlags = [ "-DUPSTREAM_SRC=${patched}" "-DRAPIDJSON_INCLUDE_DIR=${host.rapidjson}/include" ];
  dontStrip = false;
}
