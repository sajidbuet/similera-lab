#!/bin/sh
# Builds similera-celox, the simulator of the desktop's live board runs (phase 9h): Celox at a fixed commit with SIMILERA's patch.
# Usage: sh tools/build-celox.sh [folder for the program]   (CARGO_BUILD_JOBS limits the load; CARGO_TARGET_DIR as usual)
# Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
set -eu
top=$(cd "$(dirname "$0")/../celoxsim" && pwd); here="$top/app"; commit=93c36b5a0d2945a3b13421ef927216b81328aef3; src="$top/celox/src"
if [ ! -d "$src/.git" ]; then
  git -c core.autocrlf=false clone --filter=blob:none --no-checkout https://github.com/celox-sim/celox "$src"
  git -C "$src" -c core.autocrlf=false checkout -q "$commit"
  git -C "$src" apply --whitespace=nowarn "$top/celox/celox-93c36b5.patch"
fi
[ "$(git -C "$src" rev-parse HEAD)" = "$commit" ] || { echo "celox/src is not at $commit" >&2; exit 1; }
cd "$here"
# Celox turns warnings into errors for its own compiler version, and asks for a newer Rust than it needs
# the program must not name the folders of the PC that built it (as in build-release.ps1)
w() { cygpath -w "$1" 2>/dev/null || echo "$1"; }; home=$(w "${USERPROFILE:-$HOME}"); repo=$(w "$top/../..")
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\037%s\037%s\037%s' --cap-lints warn "--remap-path-prefix=$home=~" "--remap-path-prefix=$repo=similera")"
cargo build --release --locked --ignore-rust-version
if grep -qaF "$home" "${CARGO_TARGET_DIR:-$here/target}/release/similera-celox.exe"; then echo "similera-celox.exe names a folder of this PC" >&2; exit 1; fi
[ $# -eq 0 ] || cp "${CARGO_TARGET_DIR:-$here/target}/release/similera-celox.exe" "$1/"
