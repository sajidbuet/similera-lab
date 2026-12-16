Copyright (c) 2026 Sajid Muhaimin Choudhury.

# Proof for NOTICES.md section 5 item 3: no LGPL Eigen code in the shipped `nextpnr-himbaechel.exe` (2026-12-16)

Labels: [M] measured here on 2026-12-16, [D] documented, [I] inferred. Follows
`docs/research/measurements/licence/eigen-readline-feasibility-2026-12-16.md` section 1.4 (options 1 and 2). Machine: this PC, WSL 2
Ubuntu, Nix 2.35.6. Nothing in `C:\Research\similera-bundle-inputs` or any release folder was changed. Nothing was committed.
Work directory in WSL: `~/eigen-mpl2-proof` (scripts in the session scratchpad: `eval.sh`, `build.sh`, `quick2.sh`).

## Result

**The MPL2-only build is byte-identical to the shipped exe [M].** With `-DEIGEN_MPL2_ONLY` on every C++ compile line, the build succeeds
and produces `nextpnr-himbaechel.exe` with SHA-256 `bf96515929e866da742577a0614a3bece4add790e96e8af1a78cc5919742949c` (6,038,408 B). That is
the same hash as:

| File | SHA-256 |
|---|---|
| New MPL2-only build: `/nix/store/sby3arafnhq31ijq0qmwzfiz3kvpi77r-nextpnr-himbaechel-xilinx-win-x86_64-w64-mingw32-main-e3000d0/bin/nextpnr-himbaechel.exe` | `bf96515929e866da742577a0614a3bece4add790e96e8af1a78cc5919742949c` |
| Original build output: `/nix/store/5mxb1pqnyxjllc4jpvgbin31qx93mba3-...-main-e3000d0/bin/nextpnr-himbaechel.exe` | `bf96515929e866da742577a0614a3bece4add790e96e8af1a78cc5919742949c` |
| `C:\Research\similera-bundle-inputs\xilinx\nextpnr-himbaechel.exe` | `bf96515929e866da742577a0614a3bece4add790e96e8af1a78cc5919742949c` |
| `C:\Research\similera-release\1.0.0-beta.1\lab\xilinx\nextpnr-himbaechel.exe` | `bf96515929e866da742577a0614a3bece4add790e96e8af1a78cc5919742949c` |

Eigen's `Eigen/src/Core/util/NonMPL2.h` is `#ifdef EIGEN_MPL2_ONLY` / `#error Including non-MPL2 code in EIGEN_MPL2_ONLY mode` [M, read in
`/nix/store/ddvs2jp2...-eigen-3.4.1`], and in Eigen 3.4.1 it is included only by the two LGPL files
`unsupported/Eigen/src/IterativeSolvers/{ConstrainedConjGrad,IterationController}.h` [M, `grep -rl NonMPL2`]. A successful build with the
macro therefore means no translation unit reached an LGPL Eigen header, and identical bytes mean the shipped file is that build. Because the
hashes match, the "differ" branch of the task (running `--version`/`--help` on a new exe) did not apply and was not run.

## 1. Recipe and derivation identity

- `build-mpl2.nix` (new, `docs/research/measurements/v2-toolchain/nextpnr-xadc/build-mpl2.nix`) = `build.nix` plus two lines in `win`:
  `makeFlags = [ "VERBOSE=1" ];` and `"-DCMAKE_CXX_FLAGS=-DEIGEN_MPL2_ONLY"` in `cmakeFlags`. `bbasm`, sources and nixpkgs unchanged.
- **Line endings matter [M].** The working-tree `build.nix` has CRLF line ends (`file`: "ASCII text, with CRLF line terminators"). Evaluated
  as is, the `bbasm` `installPhase` string contains `\r`, so it gives a different derivation
  (`hgpz6ap1...drv`, bbasm `xa6yygva...drv`, output `f2d6r0yp...`, not in the store). With CR stripped (`tr -d "\r"`), `build.nix` evaluates to
  exactly the shipped derivation `/nix/store/7jpwhbncdxb5x5h2g33g1l42lvscj1rx-...-main-e3000d0.drv` (`nix eval ... win.drvPath`, exit 0), whose
  output is `5mxb1pqn...` [M: `nix-store -q --deriver` on `5mxb1pqn...` gives `7jpwhbnc...drv`]. All builds below used LF copies in
  `~/eigen-mpl2-proof` (SHA-256 of the LF copies: `build.nix` `3fe77ae6...52c7`, `build-mpl2.nix` `5e2509ff...e087`).
  [I] Recommend `*.nix text eol=lf` in `.gitattributes` so a checkout reproduces the recorded derivation (not done; author's call).
- Evaluation offline [M]: `nix eval --impure --offline --option substitute false --raw -f build-mpl2.nix win.drvPath` gives
  `/nix/store/isyldf2wxdsffqx7v8zbdwnqrp42g076-...-main-e3000d0.drv`, exit 0; `bbasm.outPath` = `/nix/store/45afxbd5...-nextpnr-bbasm-native-main-e3000d0`
  (the bbasm the shipped build used). `builtins.getFlake`/`fetchGit` were served from the local cache.
- `nix derivation show` diff, `7jpwhbnc...drv` against `isyldf2w...drv` [M]: only (1) `cmakeFlags` gains `-DCMAKE_CXX_FLAGS=-DEIGEN_MPL2_ONLY`,
  (2) new `makeFlags: "VERBOSE=1"`, (3) the output path (`5mxb1pqn...` to `sby3araf...`). All input derivations and sources are identical.

## 2. Full build (option 2)

Command [M] (in `~/eigen-mpl2-proof`):

```
nix build --impure --offline --option substitute false -L -f build-mpl2.nix win -o result-win-mpl2 > build.log 2>&1
```

- Exit 0. Start 2026-12-16T23:05:18+06:00, end 23:08:46+06:00, **208 s** wall.
- Only `isyldf2w...drv` was built (one `building '...drv'` line in the log); no download lines in `build.log` (`grep -ciE "unable to download|downloading"` = 0).
- 64 `Building CXX object` lines; 66 lines carry `EIGEN_MPL2_ONLY`. The Eigen translation unit's compile line, verbatim from `build.log`:

```
cd /build/source/build/himbaechel && /nix/store/b4pdkn2fwl6q51s1vas7wnbgi0l4rbk8-x86_64-w64-mingw32-gcc-wrapper-16.2.0/bin/x86_64-w64-mingw32-g++ -DARCHNAME=himbaechel -DARCH_HIMBAECHEL -DBOOST_ATOMIC_NO_LIB -DBOOST_CHRONO_NO_LIB -DBOOST_CONTAINER_NO_LIB -DBOOST_DATE_TIME_NO_LIB -DBOOST_IOSTREAMS_NO_LIB -DBOOST_PROGRAM_OPTIONS_NO_LIB -DBOOST_RANDOM_NO_LIB -DBOOST_REGEX_NO_LIB -DBOOST_THREAD_NO_LIB -DNEXTPNR_NAMESPACE=nextpnr_himbaechel -DNO_GUI -DNO_PYTHON -DNO_RUST @CMakeFiles/nextpnr-himbaechel.dir/includes_CXX.rsp -DEIGEN_MPL2_ONLY  -Wall -Wextra -Wno-unused-parameter -Wno-missing-field-initializers -Wno-array-bounds -Wno-format-truncation -fPIC -O3 -g -pipe -std=gnu++17 -MD -MT himbaechel/CMakeFiles/nextpnr-himbaechel.dir/__/common/place/placer_heap.cc.obj -MF CMakeFiles/nextpnr-himbaechel.dir/__/common/place/placer_heap.cc.obj.d -o CMakeFiles/nextpnr-himbaechel.dir/__/common/place/placer_heap.cc.obj -c /build/source/common/place/placer_heap.cc
```

- Hashes: see the table above (`sha256sum` in WSL on all four files, `/mnt/c/...` for the Windows paths, read-only).

## 3. Single-TU check and negative controls (option 1)

Run outside the Nix build sandbox with the same cross compiler wrapper
(`/nix/store/b4pdkn2f...-x86_64-w64-mingw32-gcc-wrapper-16.2.0/bin/x86_64-w64-mingw32-g++`, "x86_64-w64-mingw32-g++ (GCC) 16.2.0"), the
same defines and flags as the line above plus `-D__USE_MINGW_ANSI_STDIO=1` (the derivation's `NIX_CFLAGS_COMPILE`), source
`/nix/store/r71yvkjl...-source`, Eigen `/nix/store/ddvs2jp2...-eigen-3.4.1/include/eigen3`, MinGW Boost 1.91.0-dev, mcfgthread 2.5.1-dev and
mingw_w64-pthreads 14.0.0 headers. The include list was written by hand (`-I` for `common/kernel`, `common/place`, `common/route`, `common`,
`himbaechel`, `3rdparty/{json11,oourafft,imgui}`, `-isystem` for the libraries), not taken from CMake's `includes_CXX.rsp`, so this is a
check of the same source with the same compiler and macros, not the identical command; section 2 holds the identical command. Script:
`quick2.sh` (scratchpad); outputs in `~/eigen-mpl2-proof/quick/`.

| Case | Command (abbreviated) | Exit | Result |
|---|---|---|---|
| A | `g++ $DEFS $INC -DEIGEN_MPL2_ONLY $FLAGS -H -o placer_heap.obj -c common/place/placer_heap.cc` | 0 | Compiles (21 warning lines, none from Eigen; format warnings in `placer_heap.cc` 216/243). `-H` lists 169 distinct Eigen headers, 0 under `unsupported/`, `NonMPL2.h` not opened. Top modules: `Eigen/Core`, `Eigen/IterativeLinearSolvers`, `Eigen/OrderingMethods`, `Eigen/SparseCore`. Object SHA-256 `789595ca...4a5b`. |
| B | A plus `-include unsupported/Eigen/src/IterativeSolvers/IterationController.h` | 1 | `NonMPL2.h:2:2: error: #error Including non-MPL2 code in EIGEN_MPL2_ONLY mode` (then follow-on `size_t` errors from the forced early include). |
| C | `g++ -DEIGEN_MPL2_ONLY -isystem $EIGEN ... -std=gnu++17 -fsyntax-only neg.cc`, with `neg.cc` = `#include <cstddef>`, `#include <Eigen/Core>`, `#include <unsupported/Eigen/src/IterativeSolvers/IterationController.h>`, `int main(){return 0;}` | 1 | `NonMPL2.h:2:2: error: #error Including non-MPL2 code in EIGEN_MPL2_ONLY mode` (only error). |
| D | C without `-DEIGEN_MPL2_ONLY` | 0 | Compiles: the failure in C is caused by the macro alone. |

Note [M]: a first negative-control attempt with `#include <unsupported/Eigen/IterativeSolvers>` compiled with exit 0, because in Eigen
3.4.1 that module header does not include the two LGPL files; the LGPL header itself is therefore included directly in C.

## 4. Deviation: unintended network fetch (reported, not part of the proof)

A first attempt at option 1 used `nix-shell --option substitute false /nix/store/7jpwhbnc...drv` to get the build environment. `nix-shell`
has no `--offline` flag, and it needs `bash-interactive`, which was not in the store, so Nix began building it from the bootstrap chain.
`substitute false` does not stop fixed-output (source download) derivations: **29 source archives/patches were downloaded into `/nix/store`**
[M: their outputs are now valid] (for example `musl-1.2.6.tar.gz`, `Python-3.14.6.tar.xz`, `mpfr-4.2.2.tar.xz`, `zlib-1.3.2.tar.xz`, `tar-1.35`,
`xz-5.8.3/5.8.4`, `autoconf-2.69.tar.xz`, bash 5.3 patches 001-011, `CVE-2026-58051/66032..66035.patch`). The run then failed (a dependency
failed; musl's first attempts timed out) after 164 s, exit 1. Nothing was installed into any profile and no build was finished from
these. The paths are unrooted and can be removed with `nix-store --delete` on them or `nix-collect-garbage` (not done). The quick check was
then redone without `nix-shell` (section 3). The full build (section 2) fetched nothing.

## 5. Proposed closing text for NOTICES.md section 5 item 3

> 3. **Eigen: closed (2026-12-16).** `nextpnr-himbaechel.exe` contains no LGPL Eigen code. Proof: the build recipe with
> `-DEIGEN_MPL2_ONLY` added to every C++ compile (`docs/research/measurements/v2-toolchain/nextpnr-xadc/build-mpl2.nix`) builds without
> error, and its `nextpnr-himbaechel.exe` is byte-identical to the shipped one (SHA-256 `bf965159...949c`). With that macro, Eigen stops the
> compile with `#error` if any of its LGPL-licensed headers is included (negative control recorded). Evidence: `docs/research/measurements/licence/eigen-mpl2-proof-2026-12-16.md`. The Eigen 3.4.1 source archive stays
> listed for `SOURCES\` (MPL-2.0 section 3.2).

[I] Follow-ups for the author: build future nextpnr versions from `build-mpl2.nix` (or add the flag to `build.nix`) so the check stays
in force; consider `.gitattributes` `*.nix eol=lf` (section 1).
