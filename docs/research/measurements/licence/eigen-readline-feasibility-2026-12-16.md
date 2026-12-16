Copyright (c) 2026 Sajid Muhaimin Choudhury.

# Feasibility: closing NOTICES.md section 5 items 3 (Eigen) and 8 (Readline), 2026-12-16

Labels: [M] measured here on 2026-12-16 (command named), [D] documented (file named), [I] inferred. Read-only study: nothing was built,
installed, downloaded or committed. Shipped bundle examined: `C:\Research\similera-release\1.0.0-beta.1\lab` ("the bundle").
Tools: `objdump`, `strings`, `c++filt` from `C:\Users\Sajid\scoop\apps\mingw\current\bin`; Nix queries in WSL Ubuntu (`nix-store -q`,
`nix derivation show`, `nix log`, all read-only). Source archives read from `C:\Research\third-party-sources` (copies extracted to the
session scratchpad, not into the repository).

## 1. Item 3: Eigen in `xilinx\nextpnr-himbaechel.exe`

### 1.1 Which build ships, and its recipe

- The shipped exe is the XADC build of 2026-12-09, not the first K2 build. [M] SHA-256 of the bundle's `xilinx\nextpnr-himbaechel.exe` =
  `bf96515929e866da742577a0614a3bece4add790e96e8af1a78cc5919742949c`. That equals
  `/nix/store/5mxb1pqnyxjllc4jpvgbin31qx93mba3-nextpnr-himbaechel-xilinx-win-x86_64-w64-mingw32-main-e3000d0/bin/nextpnr-himbaechel.exe`
  in WSL (6,038,408 B) and the value in `docs/research/measurements/v2-toolchain/README.txt` section 1. The K2 build
  (`k2/out/nextpnr-himbaechel.exe`, 5,373,391 B) is an older build and does not ship.
- Recipe [D]: `docs/research/measurements/v2-toolchain/nextpnr-xadc/build.nix`. This is the K2 recipe (`k2/nextpnr-win/build.nix`) on pinned
  sources: openXC7/nextpnr `e3000d059ddb...` with submodules, prjxray-db `837a9631...`, and nixpkgs `81aaf405...`. It builds a native
  `bbasm` (imported through `BBA_IMPORT`) and then does a `pkgsCross.ucrt64` cross build (MinGW-w64 GCC 16.2.0, Boost 1.91). Settings:
  `-DUSE_OPENMP=OFF -DUSE_IPO=OFF`, `NIX_CFLAGS_COMPILE=-D__USE_MINGW_ANSI_STDIO=1`, and Eigen from the *Linux* package
  (`-DEigen3_DIR=${host.eigen}/...`). Eigen is header-only, so the cross build uses only its headers. Run from WSL with
  `nix build --impure -f build.nix win`.
- Derivation [M] (`nix derivation show /nix/store/7jpwhbncdxb5x5h2g33g1l42lvscj1rx-...-main-e3000d0.drv`):
  `cmakeFlags` = `-DARCH=himbaechel -DHIMBAECHEL_UARCH=xilinx -DBUILD_GUI=OFF -DBUILD_PYTHON=OFF -DBUILD_TESTS=OFF
  -DHIMBAECHEL_PRJXRAY_DB=/nix/store/1h0ljd1v...-source -DHIMBAECHEL_XILINX_DEVICES= -DCMAKE_BUILD_TYPE=Release -DUSE_OPENMP=OFF -DUSE_IPO=OFF
  -DBBA_IMPORT=/nix/store/45afxbd5...-nextpnr-bbasm-native-main-e3000d0/bba-export.cmake
  -DEigen3_DIR=/nix/store/ddvs2jp20rjk5577jgsbvxq5710b5g6r-eigen-3.4.1/share/eigen3/cmake` plus the cross-system flags.
  `src` = `/nix/store/r71yvkjlq8czhg69xb5zjplc4k4khh98-source`.

### 1.2 Can it be rebuilt here now?

- WSL Ubuntu (WSL 2) and Nix 2.35.6 are present; the PC has 16 threads and WSL has 15 GiB RAM [M: `wsl -l -v`, `nix --version`, `nproc`, `free -g`].
- Source tree present [M]: `r71yvkjl...-source` (nextpnr e3000d0), `1h0ljd1v...-source` (prjxray-db), the Eigen store path `ddvs2jp2...`
  and the native `bbasm` output are all in the store.
- Toolchain present [M]: every input-derivation output the build uses is valid in the store (`nix-store --check-validity`): stdenv,
  cmake 4.5.0, python3 3.14.10, MinGW Boost 1.91.0 (out, dev), mingw_w64-pthreads 14.0.0, bzip2, xz, zlib, zstd (MinGW), eigen-3.4.1 and
  bbasm. Only unused `-doc`/`-man`/`-debug`/`-info` outputs are missing. A valid stdenv path implies that its closure (the cross GCC) is valid.
- Evaluation of `build.nix` calls `builtins.getFlake` and `builtins.fetchGit`. `~/.cache/nix` holds fetcher and git caches [M]. Whether
  evaluation succeeds offline: Could not verify (not run).
- Build size [M, `nix log` of the derivation]: 64 C++ objects plus one link. Only one translation unit includes Eigen (section 1.3).
- Time estimate [I]: with all inputs cached, only the `win` derivation is rebuilt: about 5 to 15 minutes wall time on this PC. K2's
  `results.md` says "the build itself takes a few minutes on this PC". No timing was stored for the XADC build. The `bbasm` derivation does
  not change. Chip databases are not rebuilt (`HIMBAECHEL_XILINX_DEVICES=` is empty).

### 1.3 Evidence available without a rebuild (collected now)

- Source [M, grep on `r71yvkjl...-source`]: outside `3rdparty/`, only `common/place/placer_heap.cc` includes Eigen. No non-3rdparty file
  names `unsupported/Eigen`. Three files under `3rdparty/` include Eigen, all in pybind11 (`eigen/tensor.h`, `eigen/matrix.h`,
  `tests/test_eigen_matrix.cpp`). None of them is compiled [M, `nix log`]: the only 3rdparty objects built are `json11.cpp`,
  `oourafft/fftsg.cc` and `fftsg2d.cc`. `-DBUILD_PYTHON=OFF`.
- Binary, strings [M, `strings -n 6`]: the exe carries `__FILE__` paths from Eigen's assertions. 14 distinct Eigen header paths, all under
  `include/eigen3/Eigen/src/{Core,SparseCore,IterativeLinearSolvers}/`, store path `ddvs2jp2...-eigen-3.4.1`. None is under `unsupported/`.
- Binary, symbols [M, `objdump -t` then `c++filt`]: the exe is not stripped (40,452 symbol-table lines). It has 37 Eigen symbols, from the
  classes or functions `CompressedStorage`, `conjugate_gradient`, `PlainObjectBase`, `SparseCompressedBase`, `SparseMatrix` and
  `throw_std_bad_alloc`. Zero symbols match `IterationController`, `ConstrainedConjGrad`, `constrained_cg`, `GMRES`, `MINRES`, `DGMRES`,
  `IDRS` or `BiCGSTABL`.
- Earlier [D, `58-licence-gaps.md` section 2]: the only LGPL files in Eigen 3.4.1 are two `unsupported/` headers. A stand-in file with
  nextpnr's two includes passed `-fsyntax-only -DEIGEN_MPL2_ONLY` with Windows g++ 16.2. The negative control failed as expected.

These binary checks corroborate the claim; they cannot prove it. Templates that are inlined leave no symbol, and headers without an
assertion leave no path, so absence in the binary is not proof of absence [I]. The source and binary evidence together make an LGPL
inclusion very unlikely [I, high confidence].

### 1.4 What counts as proof, cheapest first

1. **Single-TU check with the real toolchain [I: sufficient for "no LGPL Eigen file is included"].** In the derivation's build environment
   (for example `nix-shell /nix/store/7jpwhbncdxb5x5h2g33g1l42lvscj1rx-...drv`, then CMake configure as in `cmakeFlags`), compile only
   `common/place/placer_heap.cc.obj` with `-DEIGEN_MPL2_ONLY` added to `CMAKE_CXX_FLAGS`, using `make VERBOSE=1`. Record the full compiler
   command line, which must show the flag, and exit 0. Add a negative control: the same command with `-include unsupported/Eigen/src/IterativeSolvers/IterationController.h`
   must fail with the `NonMPL2.h` `#error`. Together with the source grep in 1.3 (one TU includes Eigen), this proves the claim for this
   source and these flags. Cost [I]: about 5 minutes.
2. **Full rebuild with the flag [I: the strongest; also settles it for future builds].** Add `-DEIGEN_MPL2_ONLY` to `build.nix` and keep
   it there. `cmakeFlags` (`-DCMAKE_CXX_FLAGS=-DEIGEN_MPL2_ONLY`) is preferable to `NIX_CFLAGS_COMPILE`, because a VERBOSE log then shows the
   flag on the compile line. Building succeeds only if no LGPL header is reached. Then compare the SHA-256 with `bf965159...`:
   - [I] the macro changes nothing unless `NonMPL2.h` is included, and the PE time stamp is fixed (`Time/Date 1980-01-01` [M, `objdump -p`]).
     So a byte-identical exe is likely. Then the **shipped** file is proved equal to an MPL2-only build, and nothing needs re-shipping.
   - If the bytes differ, run `nix build --check` on the original derivation first to learn whether the build is reproducible at all.
     If it is not, ship the rebuilt exe after the usual regression and board run.
   - Cost [I]: about 10 to 30 minutes, including evaluation; network may be needed for flake metadata (Could not verify).
3. Binary checks alone (section 1.3): useful as a recorded cross-check, but **not sufficient** as proof.

**Recommendation, item 3:** do option 2 (it contains option 1's evidence if the build log is kept verbose), and keep the flag in `build.nix`
permanently. If WSL time is short, option 1 is enough to change the wording to "proved for the shipped source and flags".

## 2. Item 8: GNU Readline

### 2.1 Which shipped files import it [M, `objdump -p`, every `.exe`/`.dll` of the bundle]

| File (bundle `oss\bin\`) | Imports from `libreadline8.dll` |
|---|---|
| `yosys.exe` | `add_history`, `append_history`, `clear_history`, `history_list`, `history_truncate_file`, `read_history`, `readline`, `rl_attempted_completion_function`, `rl_basic_word_break_characters`, `rl_completion_matches`, `rl_line_buffer`, `rl_readline_name`, `where_history`, `write_history` |
| `yosys-abc.exe` | `add_history`, `readline` |
| `libvvp-1.dll` (loaded by `vvp.exe`) | `add_history`, `readline` |

- `libreadline8.dll` imports `libtermcap-0.dll`. No other shipped file imports `libtermcap-0.dll`, `libedit*` or `libhistory*`. The
  trimmed `mingw64\` tree imports none of these.
- The suite also has `lib\libtextstyle-0.dll`, which imports termcap, but it is not in the bundle.
- `libreadline8.dll` in the bundle is byte-identical to the suite's `lib\libreadline8.dll` (SHA-256 `9A8B0F17...BAE9`).
- Build compilers [M, `strings`]: `libreadline8.dll` and `libtermcap-0.dll` were built with "GCC 15.1.1 20250521 (Fedora MinGW
  15.1.1-1.fc43)". `yosys.exe` reports "Yosys 0.69+212 (git sha1 6f53afa5d, Release, GNU /usr/bin/x86_64-w64-mingw32-g++ 15.2.1)".
- Other non-system imports [M]: `yosys.exe` also imports `libffi-8.dll`, `tcl86.dll`, `zlib1.dll` and the GCC runtime;
  `yosys-abc.exe` and `libvvp-1.dll` import only the GCC runtime besides Readline.

### 2.2 What Readline does in these programs [M, source read]

- Yosys `6f53afa5` (`kernel/yosys.cc` 1016-1043, `kernel/driver.cc` 76-103): Readline drives only the interactive shell (`yosys` with no
  script, or the `shell` pass): the prompt, tab completion, and the `~/.yosys_history` file. The `history` command exists only when it is
  built with Readline or editline (`yosys.cc` 1116). Without either, the shell falls back to `fgets` (lines 1027-1033).
- ABC `c90f78e8` (`src/base/main/mainUtils.c` 83-109): only the `abc NN>` interactive prompt. Without Readline it uses `fgets`.
- Icarus `633cc63a` (`vvp/stop.cc` 33-69, 566): only the interactive stop prompt (after `$stop` or Ctrl-C). Without Readline, a
  `readline_stub` is compiled in.
- SIMILERA runs all three non-interactively: scripted Yosys, `yosys-abc` started by Yosys, and `vvp` on a file (`labrun.rs` 183 passes
  `-n`). `packcheck.rs` 24 refuses the `shell` and `history` commands in pack scripts [M].

### 2.3 Option (a): keep Readline and meet GPL-3.0 with complete corresponding source

GPL-3.0 section 1 [D, `licenses/GPL-3.0.txt` 134-145]: "Corresponding Source" is "all the source code needed to generate, install, and
... run the object code and to modify the work, including scripts to control those activities", and it includes "the source code for
shared libraries and dynamically linked subprograms that the work is specifically designed to require".

Gaps in the current `SOURCES\` for the three combined works:

1. **Yosys submodules are missing [M, `tar -tzf`].** `yosys-6f53afa5d9ac.tar.gz` is a GitHub archive. Its submodule folders are empty: `abc`,
   `libs/cxxopts`, `libs/fmt`, `libs/tomlplusplus`, `libs/boost_regex`, `libs/slang`, `libs/symfpu` and `frontends/slang/lib` (sv-elab),
   per its `.gitmodules`. The yosys-slang archive (top folder `sv-elab-1582cc2d...`) also has empty `third_party/slang` and
   `third_party/fmt`. NOTICES section 5 item 5 already lists the yosys-slang part.
2. **Build scripts are missing.** The oss-cad-suite-build recipes that made build 20261007 are not in `SOURCES\` [M, listing], and the
   commit used: Could not verify. The build environment appears to be Fedora MinGW (fc43), going by the compiler strings above [I].
3. **The exact Readline and termcap sources are not known.** The DLLs come from Fedora MinGW builds [M, strings], so Fedora's packaged
   sources and patches may be the exact input [I]. Could not verify. The GNU `readline-8.3` and `termcap-1.3.1` archives are the nearest
   published sources ("approximate" already for termcap).
4. **Icarus was built "-dirty"** [D, NOTICES]: the uncommitted changes cannot be recovered from the release. The exact source cannot
   be supplied [I].
5. **Libraries `yosys.exe` requires:** `tcl86.dll`, `libffi-8.dll` and `zlib1.dll` are dynamically linked and required. Whether they fall
   under "specifically designed to require" is a legal reading [I]; their sources are not in `SOURCES\` [M]. GCC is "approximate" (15.2.0
   for Fedora 15.1.1/15.2.1).
6. ABC: `abc-yosyshq-c90f78e87a8d.tar.gz` is present. Whether it equals the commit Yosys pins as its `abc` submodule: Could not verify.

- Effort [I]: about 1 day. Fetch the 7+2 submodule trees at the pinned commits (needs network and the author's go-ahead), the suite's
  recipe repository at the 20261007 tag, and the Fedora source packages if they can be identified; then manifest and hashes.
  `SOURCES\` grows; the size was not estimated.
- Risk: items 3 and 4 cannot be shown to be "exact", so (a) leaves residual "approximate" entries.
- Users: no change.

### 2.4 Option (b): rebuild without Readline

Build switches [M, source read]:
- **Yosys** (now CMake; there is no `Makefile` at `6f53afa5`): `-DYOSYS_WITHOUT_READLINE=ON -DYOSYS_WITHOUT_EDITLINE=ON` (`CMakeLists.txt`
  59-60, 314-315). `CMakeLists.txt` 171-175 warns for MinGW GCC older than 16.0.0. The integrated ABC gets `ABC_USE_READLINE` only when
  `YOSYS_ENABLE_READLINE` is set (`cmake/YosysAbc.cmake` 66, 91), so one switch covers `yosys-abc.exe` too.
- **ABC standalone:** `make ABC_USE_NO_READLINE=1` (`Makefile` 112-123; README 122-123). CMake sets it when Readline is not found
  (`CMakeLists.txt` 50-51).
- **Icarus:** `configure.ac` has **no** `--without-readline` option. It runs `AC_CHECK_LIB(readline, readline)` and
  `AC_CHECK_HEADERS(readline/readline.h ...)` (lines 197-206), and `vvp/config.h.in` 53-57 defines `USE_READLINE` only if both are found.
  Two ways to turn it off [I, standard autoconf behaviour, not tried]: build where no Readline headers or libraries are visible, or pass
  `ac_cv_lib_readline_readline=no ac_cv_header_readline_readline_h=no` to `configure`.

What exists here [M]:
- On Windows: CMake, Ninja, `make`, and MinGW-Builds GCC 16.2.0 (scoop `mingw`).
- MSYS2 with `mingw-w64-ucrt-x86_64-gcc 16.2.0-7`, `flex`, `bison`, `autoconf` 2.69-2.73, `make`, `python`, `libffi` and ucrt64 `zlib`.
  The MSYS2 `libreadline` 8.3 is installed (msys runtime); it must stay out of the include and library paths.
- Not installed: `gperf` (Icarus needs it), Tcl, ucrt64 `pkgconf`.
- Docker: not found. The WSL/Nix cross route that built nextpnr is available. Whether nixpkgs builds Yosys or Icarus for `ucrt64`:
  Could not verify.

Effort [I]:
- Icarus is about 0.5 to 1 day (autotools in MSYS2 ucrt64, plus `gperf`).
- ABC comes with Yosys.
- Yosys is about 1 to 3 days: submodules (network), yosys-slang must be built in (SIMILERA uses `read_slang`), Tcl/libffi or
  `YOSYS_WITHOUT_TCL`/`LIBFFI`, and MinGW quirks.
- Then the full regression (1,193 tests) and board runs.

Risks:
- SIMILERA would ship its own Yosys build instead of the suite's. Results, speed and the known native `abc9` behaviour (K2 `results.md`)
  must be re-checked.
- A new recipe must be recorded the way K2 was.

Gains:
- `yosys.exe` and `yosys-abc.exe` return to ISC / ABC terms, so their source no longer needs to be shipped [I].
- `libreadline8.dll` and `libtermcap-0.dll` leave the bundle; no other shipped file imports them [M].
- Icarus stays GPL-2.0, but it would be our own build of a known commit. That also closes the "-dirty" gap.

What changes for users:
- Only the interactive shells lose editing: no line editing, tab completion or history file in the `yosys` shell, and the `history`
  command is gone. The same applies to the `abc NN>` prompt and to `vvp`'s stop prompt.
- Windows console line input still gives basic editing and in-session recall [I, Windows console behaviour, not tested here].
- SIMILERA's GUI and CLI flows do not use these prompts [M, 2.2].

### 2.5 Option (c): editline (BSD) instead of Readline

- Only Yosys supports editline (`YOSYS_ENABLE_EDITLINE`, `#include <editline/readline.h>`, CMake `pkg_config_import(editline MODULES libedit)`).
  ABC and Icarus have no editline path [M, source read], so they still need option (b).
- On Windows, the MSYS2 sync database lists `mingw-w64-ucrt-x86_64-wineditline 2.208-1`, "An EditLine API implementation for the native
  Windows Console" [M, `pacman -Ss`, local database]. Three things Could not verify: its licence; whether it provides the `libedit`
  pkg-config module that Yosys's CMake looks for; and whether it covers the history calls Yosys uses (`where_history`, `history_get`,
  `write_history`).
- Effort: (b) plus about 0.5 to 1 day [I]. The benefit is line editing in the Yosys shell only, which SIMILERA does not use.

### 2.6 Option (d), noted only: a replacement `libreadline8.dll`

An Apache-2.0 stub DLL exporting the 14 names above (`fgets`-based), with the suite's binaries left unchanged, would take hours [I]. It does
not settle the question: the three binaries were compiled against GPL Readline headers, and whether they would still be works "based on"
Readline is a legal question that this study cannot answer. Not recommended as the closing step.

**Recommendation, item 8:**
- For the current lab-only use, keep (a) but close gaps 1 and 2: the Yosys and yosys-slang submodules, and the suite recipe at the
  20261007 tag. Record gaps 3 to 5 as "approximate / Could not verify".
- Before any wider public release, do (b): rebuild Yosys (with its ABC) and Icarus without Readline. Use the Yosys CMake switches above,
  and for Icarus the autoconf cache variables or an environment with no Readline. Then drop `libreadline8.dll` and `libtermcap-0.dll`.
  Users lose only interactive line editing, which the flows do not use.
- (c) adds work for a feature SIMILERA does not need. (d) leaves the legal question open.
- Any of these needs the author's go-ahead: network fetches, new packages (`gperf`, Tcl), and a change of the bundle's provenance.
