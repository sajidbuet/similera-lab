Copyright (c) 2026 Sajid Muhaimin Choudhury.

# Missing corresponding sources for the Lab bundle, fetched 2026-12-16

DRAFT for the author's review. Not legal advice. Scope: gaps of `eigen-readline-feasibility-2026-12-16.md` item 8 (section 2.3) and the
additions requested after `dll-audit-2026-12-16.md`. Downloads approved by the author on 2026-12-16 (official upstream or the distribution
that built the binary only). Nothing installed, nothing committed. `NOTICES.md`, `SOURCE-OFFER.md` and `licenses/SOURCE-ARCHIVES.txt` were
**not** edited; section 6 proposes changes. Work of the parallel agent (`exact-sources-2026-12-16.md`: libftdi, GCC runtime, termcap,
yosys-slang plugin submodules) is reused, not repeated.

Labels: **[M]** measured here (command named), **[D]** documented (source named, read 2026-12-16), **[I]** inferred.
Bundle examined read-only: `C:\Research\similera-release\1.0.0-beta.1\lab`. All new files are in `C:\Research\third-party-sources` under new
names (nothing overwritten). Scripts used are in the session scratchpad (`scripts\`), described below so the steps can be repeated.

## 1. Results in short

| Gap | Now | Status |
|---|---|---|
| Yosys 6f53afa5d submodules empty | `yosys-6f53afa5d9ac-with-submodules.tar.gz`: Yosys + all 8 submodules + 2 nested, at the gitlink commits | **Exact** (gitlinks of the tree; `yosys.exe` embeds `8911a6ca…` and `545f88b2…` [M]) |
| OSS CAD Suite build scripts | `oss-cad-suite-build-2026-10-07-9d4239fe6d4b.tar.gz` | **Exact** for the recipe repository at tag `2026-10-07` (see 3 for what it does not pin) |
| Readline | `mingw-readline-8.3-2.fc43.src.rpm` | **Exact**: DLL SHA-256 = Koji file digest [M] |
| termcap | (other agent) `mingw-termcap-1.3.1-39.fc43.src.rpm` | Exact (their report) |
| tcl86.dll, libffi-8.dll, zlib1.dll, libbz2-1.dll, libwinpthread-1.dll (`oss\`) | Fedora SRPMs of the matching builds | **Exact**: all five DLL SHA-256 = Koji file digests [M] |
| Icarus "-dirty" | `iverilog-633cc63a1a8f-oss-cad-suite-build-2026-10-07-windows.diff` + recipe in the build-scripts archive | **Explained** [I, high confidence]: no patch files; the recipe `sed`-edits 6 tracked `Makefile.in` files before `make`, and `git describe --dirty` then marks the tree dirty |
| MCF Gthread (`xilinx\libmcfgthread-2.dll`) | `mcfgthread-v2.5-ga.1-061b185964d8.tar.gz` | **Exact**: archive's Nix NAR hash = nixpkgs 81aaf405 pin; DLL SHA-256 = Nix store output [M] |
| Verilator 5.054 | `verilator-v5.054-bbb60a403932.tar.gz` | Tag `v5.054` (Standard Version, Artistic-2.0 s.4/5) |
| Licence texts | folder `licence-texts-2026-12-16\` (34 files + `MANIFEST.txt`) | see 5 |

## 2. Yosys with submodules [M]

Method (scratchpad `scratchpad\yosys-src`):

```
git clone --filter=blob:none --no-checkout https://github.com/YosysHQ/yosys.git yosys
git -C yosys checkout 6f53afa5d9acff8d0baf911f39d5386f71d4c6da
git -C yosys submodule update --init --recursive --filter=blob:none
python -I combine_archives.py <yosys dir> yosys-6f53afa5d9ac yosys-6f53afa5d9ac-with-submodules.tar.gz
```

`combine_archives.py` runs `git archive <HEAD>` in the superproject and in each submodule (recursively, as `git submodule status` lists
them), re-roots every entry under `yosys-6f53afa5d9ac/<path>/`, keeps git archive's mtimes, sets uid/gid 0, adds `SUBMODULES.txt`
(path, commit, remote) and writes gzip with header mtime 0. Two runs gave the same SHA-256 (`eb44240a…f462`), so the archive is
reproducible from the commits. All 3,250 file names of the existing GitHub archive `yosys-6f53afa5d9ac.tar.gz` are in it (8,205 files in
all). `export-ignore` attributes are honoured, as in GitHub archives.

Gitlinks at `6f53afa5d` (`git ls-tree -r HEAD`, `.gitmodules`):

| Path | Repository | Commit | `git describe` |
|---|---|---|---|
| `abc` | https://github.com/YosysHQ/abc | `c90f78e87a8d74e8b9dee9064bed998caabcd216` | v0.69-70 (= existing `abc-yosyshq-c90f78e87a8d.tar.gz`) |
| `frontends/slang/lib` (sv-elab) | https://github.com/povik/sv-elab | `8911a6ca2bece247df266de59e8ba2cf9dac1031` | 2026-09-08-16 |
| `…/lib/third_party/fmt` | https://github.com/fmtlib/fmt.git | `1be298e1bd68957e4cd352e1f676f00e07dcfb57` | 12.2.0 |
| `…/lib/third_party/slang` | https://github.com/MikePopoloski/slang.git | `545f88b2ed3a2d20325fbd17413af177a6bca72f` | v12.0 |
| `libs/boost_regex` | https://github.com/MikePopoloski/regex | `2b3ac0834f31086c6e3c0e0ceb8516e427d5c39d` | boost-1.91.0 |
| `libs/cxxopts` | https://github.com/jarro2783/cxxopts | `4bf61f08697b110d9e3991864650a405b3dd515d` | v3.2.1 |
| `libs/fmt` | https://github.com/fmtlib/fmt | `a00f82c6b66dcae15503ba19c1598b2733057dea` | 12.2.0-33 |
| `libs/slang` | https://github.com/MikePopoloski/slang | `545f88b2ed3a2d20325fbd17413af177a6bca72f` | v12.0 |
| `libs/symfpu` | https://github.com/YosysHQ/symfpu | `5d5e50867437fe5cabd6ab5aad3b3808ec86701f` | branch floatWithStatusFlags |
| `libs/tomlplusplus` | https://github.com/marzer/tomlplusplus | `a43ad3787293f4a46b1d70c0924b5a25d10e79fc` | v3.4.0-49 |

Findings:
- `yosys.exe` has a **built-in** slang frontend (Yosys CMake `YOSYS_WITHOUT_SLANG` defaults OFF, `CMakeLists.txt` 61, 319, 475) and embeds the
  strings `8911a6ca…` and `545f88b2…` [M, `strings -n 8`]. The suite also ships the separate plugin `oss\share\yosys\plugins\slang.so`
  (yosys-slang `1582cc2d`, other agent). These are two different slang builds; which one `read_slang` uses in SIMILERA's flows (built-in, or
  the plugin if loaded with `-m slang`): Could not verify (not examined).
- The built-in frontend uses Yosys's own `libs/fmt` (`a00f82c6`) and `libs/tomlplusplus` (`a43ad378`), not the commits the plugin uses
  (`1be298e1`, `30172438`) [D, gitlinks]. The archive covers both trees.
- `libs/symfpu` is dual GPL-3.0 **or** BSD-3-Clause (`libs/symfpu/LICENSE`). Whether symfpu is compiled into `yosys.exe`: Could not verify.
  If so, it can be used under BSD-3-Clause [I].

## 3. OSS CAD Suite build scripts [M]

- `gh api repos/YosysHQ/oss-cad-suite-build/git/ref/tags/2026-10-07` → commit `9d4239fe6d4b5784cde10918216209a6658d56d3` (2026-09-28,
  "Remove unneeded patch"). The same commit carries the nightly tags 2026-09-29 to 2026-10-07 (`git tag --points-at`), and no commit lies
  between it and 2026-10-08 on `main` (`commits?until=2026-10-08`). The suite's `VERSION` file is `20261007`.
- Archive: `git archive --format=tar.gz --prefix=oss-cad-suite-build-2026-10-07/ 9d4239fe…`; commit id read back from the pax header.
- What the recipe pins and what it does not [D, files at the tag]: `default/rules/*.py` fetch `origin/main` / `origin/master` of each tool at
  build time (the revisions are recorded only in the suite's `license\LICENSE.*`); the Windows image is `docker/cross-windows-x64/Dockerfile`
  (`FROM fedora:43`, `dnf install mingw64-readline mingw64-tcl …`, unpinned package versions, also GMP 6.3.0 / MPFR 4.2.1 / bison 3.8.2
  downloaded and built into the image). Fedora package NVRs are therefore established by hash (section 4), not by the recipe.

## 4. Fedora MinGW libraries [M]

Koji hub XML-RPC (`getBuild`, `listTagged f43`, `listRPMs`, `listRPMFiles`, `getBuildrootListing`, `getRPM`, `getRPMChecksums`), scripts
`koji.ps1`, `koji_filedigest.ps1`, `koji_gcc.ps1`. Every shipped DLL's SHA-256 equals Koji's per-file digest in the named RPM:

| Shipped file (`oss\bin\`) | bytes | SHA-256 (= Koji digest) | Koji binary RPM | Buildroot compiler |
|---|---|---|---|---|
| `libreadline8.dll` | 316921 | `9a8b0f17791a91aa419d35d26d4bfea668b1163492fd65a98ae8431eac16bae9` | `mingw64-readline-8.3-2.fc43` (build 2762352; 8.3-1.fc43 differs, other agent) | mingw64-gcc-15.1.1-1.fc43 |
| `tcl86.dll` | 1795159 | `069d9af252fda401134f830dea0d7af49bb31cca0b91a34d4d9f67e7f627da16` | `mingw64-tcl-8.6.15-3.fc43` (2762340) | 15.1.1-1.fc43 |
| `libffi-8.dll` | 36999 | `00eb744d7ede0b6b274627207af248024d2601203182df185b490ab625c2b326` | `mingw64-libffi-3.5.1-2.fc43` (2762126) | 15.1.1-1.fc43 |
| `zlib1.dll` (also `lib\ivl\`) | 137390 | `84e998099a945872750d326f4a86a4fc275bbf1434e2de88d7d87973465ed491` | `mingw64-zlib-1.3.2-1.fc43` (2950037, f43-updates 2026-03-01) | 15.2.1-2.fc43 |
| `libbz2-1.dll` (also `lib\ivl\`) | 113950 | `8de14c88d70cbac79bc8e3fdbc9859f7abc1d397a42533d1bddf1d4268136ea7` | `mingw64-bzip2-1.0.8-16.fc43` (2762171) | 15.1.1-1.fc43 |
| `libwinpthread-1.dll` (also `lib\ivl\`) | 71906 | `ccbd0ad81d6fed75e076670710643ad02d3c390179866ad3e1fe6b9ef7bc92c2` | `mingw64-winpthreads-13.0.0-2.fc43` | (not queried) |

Source RPMs downloaded with `curl.exe` from `https://kojipkgs.fedoraproject.org/packages/<name>/<ver>/<rel>/src/<file>` (PowerShell
`Invoke-WebRequest` got a 4,483-byte anti-bot page instead; curl got the files). Size and SHA-256 equal Koji's `getRPM` size and
`getRPMChecksums` (unsigned copy) for every file:

| File | bytes | SHA-256 | Contents (`tar -tvf`) |
|---|---|---|---|
| `mingw-readline-8.3-2.fc43.src.rpm` | 3624244 | `ca5d194e19744ea9fceb486f679edccc42029d0d3466c4d5ef935a1dd9f99893` | `readline-8.3.tar.gz` (Source0 = savannah cgit snapshot of tag 8.3, 3,600,525 B, 175 entries; GNU's release tarball in `SOURCES\` is a different file, 173 entries), `readline-8.0-shlib.patch`, `readline_mingw.patch`, `mingw-readline.spec` (`%autosetup -p1`) |
| `mingw-tcl-8.6.15-3.fc43.src.rpm` | 7023187 | `e980b79c69f8adaf349b05471e420dd8aec9c58d229c5f05002f7cad9d6cf27c` | `tcl-core8.6.15-src.tar.gz`, 8 patches, spec |
| `mingw-libffi-3.5.1-2.fc43.src.rpm` | 1437907 | `e853479aa097a820b88bd72a5bc664a2647877cc479117bbc7720cabb0818246` | `libffi-3.5.1.tar.gz`, spec |
| `mingw-zlib-1.3.2-1.fc43.src.rpm` | 1367338 | `bcc9310e082d0a1a3f0c09574d3b35972ff512ed1fca20f48743787fcf0fb7f3` | `zlib-1.3.2.tar.xz`, `mingw-zlib-cmake.patch`, spec |
| `mingw-bzip2-1.0.8-16.fc43.src.rpm` | 834962 | `3bddf56e20702d37a36e0582300d78593ddc29e9f544c9b97450f7189c6fb197` | `bzip2-1.0.8.tar.gz`, 2 patches, spec |
| `mingw-winpthreads-13.0.0-2.fc43.src.rpm` | 10726812 | `399d395094093f931fab41619cded0fdbb49f06ca86eff8ead9c79e371a0c3ce` | `mingw-w64-v13.0.0.tar.bz2`, spec |

Licences: Readline GPL-3.0-or-later (source required, now exact). Tcl (TCL licence), libffi (MIT), zlib (Zlib), bzip2 (bzip2-1.0.6 form),
winpthreads (MIT + BSD-3-Clause notice): no source duty; fetched because they are small (author may drop them). `libbz2-1.dll` is imported by
no shipped binary (dll-audit 2.1).

## 5. Icarus "-dirty" [D/M/I]

- Recipe `default/scripts/iverilog.sh` at `9d4239fe`: `sh autoconf.sh`; then `sed` on `Makefile.in` and `vvp/Makefile.in` (drop
  `$(CPPFLAGS) … $(LDFLAGS)` from `$(BUILDCC)` lines) and, for `windows-x64`, `@EXEEXT@` → `.exe` in six `Makefile.in` files; then
  `./configure --host=… --enable-libvvp` and `make install`. No `.patch`/`.diff` file is applied (`default/rules/iverilog.py`: no `patches`).
- `Makefile.in` line 278 at `633cc63` builds the version with `git describe --always --dirty` [M, source read]. The generated files of
  `autoconf.sh` (`configure`, `lexor_keyword.cc`, `vhdlpp/lexor_keyword.cc`) are in `.gitignore` [M]. So the only tracked changes are the
  `sed` edits, which explains `-dirty` [I, high confidence; not proved by a rebuild].
- `iverilog-633cc63a1a8f-oss-cad-suite-build-2026-10-07-windows.diff` (12,601 B, SHA-256
  `3bf1a663eb91bf5c804b1886fef0ac42e560136edc89f21f66127ed282dd015e`): the same edits as a unified diff against the existing
  `iverilog-633cc63a1a8f.tar.gz`, produced by `iverilog_sed.py` (plain string replacement equal to the `sed` expressions; 6 files changed).

## 6. MCF Gthread and Verilator [M]

- nixpkgs `81aaf405385a4a2b475fa9983647adf5e057f87b` `pkgs/os-specific/windows/mcfgthreads/default.nix` [D, GitHub API]: version `2.5.1`,
  `fetchFromGitHub lhmouse/mcfgthread`, tag `v2.5-ga.1`, hash `sha256-vQiNWMWpxrun32gyw90jGsWLFQ13f05RpNvX0FbUSug=`, plus a build-time
  `postPatch` `sed` on `meson.build` (removes the test rules; `'cpp'`→`'c'`).
- `git ls-remote`: `v2.5-ga.1` = `061b185964d85198f577ba6d279d0cbd7f010d8a` (`v2.5-ga.2` = `e77c1b2c…`, not used).
- `mcfgthread-v2.5-ga.1-061b185964d8.tar.gz` from https://github.com/lhmouse/mcfgthread/archive/061b185964d85198f577ba6d279d0cbd7f010d8a.tar.gz,
  369,382 B, SHA-256 `1c07595026aa98c3e5b1a7b78345805de27f926635c85b213d5261246f61afd2`; pax commit id matches; `nix hash path --sri` of its
  unpacked folder (WSL) = `sha256-vQiNWMWp…SUug=`, the nixpkgs pin. The Nix store output `ry5lwlvw…-mcfgthread-x86_64-w64-mingw32-2.5.1`
  holds `bin/libmcfgthread-2.dll` with the shipped SHA-256 `2b8f3657…0b8f` (`sha256sum`).
- Licence: `LICENSE.md` = LGPL-3.0-or-later with GPL-3 section 7 permissions (GCC Runtime Library Exception 3.1; headers may be put in the
  public domain). The archive's `licenses/lgpl-3.0.txt` is byte-identical to gnu.org's `lgpl-3.0.txt` (SHA-256 `e3a994d8…`).
- `verilator-v5.054-bbb60a403932.tar.gz` from https://github.com/verilator/verilator/archive/bbb60a403932a9f695cb6ff001ceb73de6ad9234.tar.gz
  (tag `v5.054`, annotated tag object `76d93f46…`, commit `bbb60a40…`), 7,704,757 B, SHA-256
  `8c55fcaa5df7004169c3e75fce97f3c63d7769a1eeb85db6045096de40a88ec6`; commit id matches. That `verilator_bin.exe` was built from this
  tag is taken from THIRD_PARTY.md / the audit; not re-checked here.

## 7. Licence texts: `C:\Research\third-party-sources\licence-texts-2026-12-16\`

Made by `collect_licences.py` (whole files, or the leading licence comment of a source file, verbatim). `MANIFEST.txt` in the folder lists
each file with bytes, SHA-256 and origin. Total 169,106 B with the manifest.

| Files | Covers | Origin |
|---|---|---|
| `tcl-8.6.15-license.terms` | `tcl86.dll` | tarball in the Fedora SRPM |
| `libffi-3.5.1-LICENSE.txt` | `libffi-8.dll` | tarball in the Fedora SRPM |
| `zlib-1.3.2-LICENSE.txt`, `bzip2-1.0.8-LICENSE.txt`, `winpthreads-v13.0.0-COPYING.txt` | `zlib1.dll`, `libbz2-1.dll`, `oss\` `libwinpthread-1.dll` (current texts replace the 1.2.8 / 1.0.6 forms) | Fedora SRPM tarballs |
| `mcfgthread-v2.5-ga.1-LICENSE.md`, `gnu.org-lgpl-3.0.txt` | `xilinx\libmcfgthread-2.dll`; also GMP/MPFR/MPC | archive; https://www.gnu.org/licenses/lgpl-3.0.txt |
| `libftdi1-1.5-COPYING.LIB.txt` (LGPL **2.0** "Library" text), `-COPYING.GPL.txt`, `-LICENSE.txt`; `gnu.org-lgpl-2.0.txt`, `gnu.org-lgpl-2.1.txt` | `libftdi1.dll` (release text LGPL-2.0; `src/ftdi.c` says LGPL-2.1-only, audit 4.1.4), `libquadmath-0.dll` | `libftdi1-1.5.tar.bz2`; https://www.gnu.org/licenses/old-licenses/lgpl-2.0.txt and `lgpl-2.1.txt` |
| `yosys-libs-slang-545f88b2-LICENSE.txt`, `yosys-sv-elab-third_party-slang-545f88b2-LICENSE.txt` (identical) | slang MIT | Yosys tree |
| `yosys-libs-fmt-a00f82c6-LICENSE.txt`, `yosys-sv-elab-third_party-fmt-1be298e1-LICENSE.txt` (identical bytes) | fmt MIT | Yosys tree |
| `yosys-sv-elab-8911a6ca-LICENSE.txt` | built-in slang frontend (ISC) | Yosys tree |
| `yosys-libs-minisat-LICENSE.txt`, `yosys-libs-cxxopts-4bf61f08-LICENSE.txt`, `yosys-libs-tomlplusplus-a43ad378-LICENSE.txt`, `yosys-libs-symfpu-5d5e5086-LICENSE*.txt` | MiniSat MIT, cxxopts MIT, toml++ MIT, symfpu GPL-3.0 or BSD-3-Clause | Yosys tree |
| `yosys-libs-json11-header.txt` (MIT, Dropbox 2013), `yosys-libs-fst-fstapi-header.txt` (MIT, Bybell), `-fst-lz4-header.txt` (BSD-2-Clause, Collet), `-fst-fastlz-header.txt` (MIT, Hidayat), `-sha1-header.txt` (public domain), `-dlfcn-win32-header.txt` (MIT), `yosys-libs-bigint-README.txt` (public domain) | code compiled into `yosys.exe` (dlfcn-win32: whether used in this MinGW build, Could not verify) | Yosys tree, leading comments |
| `nextpnr-e3000d0-json11-LICENSE.txt` (MIT, Dropbox), `nextpnr-e3000d0-oourafft-readme.txt` (Ooura 1996-2001 permission notice), `nextpnr-e3000d0-oourafft-fftsg-header.txt` (BSD-3-Clause, UC Regents 2018-2020) | `nextpnr-himbaechel.exe` | the Nix store source `r71yvkjl…-source` used by the shipped build (copied read-only) |
| `mingw-w64-v14.x-8acff4e1-COPYING.MinGW-w64-runtime.txt` (with the Rich Felker MIT section), `mingw-w64-v14.x-8acff4e1-COPYING.txt` | static runtime in `sim.exe`, `verilator_bin.exe`; `mingw64\` | existing `mingw-w64-v14.x-8acff4e19351.tar.gz` |

Not fetched: boost_regex has no licence file in its repository root (BSL-1.0 text already in `LICENSES\Boost-1.0.txt`).

## 8. What remains approximate

- **Suite recipe**: the recipe repository is exact, but it builds tool sources from branch heads and Fedora packages from an unpinned
  `fedora:43` image; exactness rests on the commit ids in the suite's licence files and on the hash matches above, not on the recipe.
- **Icarus**: the `-dirty` cause is inferred from the recipe and the build files; not proved by a rebuild with the same image.
- **libwinpthread buildroot**, **symfpu/dlfcn-win32 inclusion** in `yosys.exe`, and which slang build `read_slang` uses: Could not verify.
- **libusb** (other agent's report 3.3): origin of the DLL still Could not verify.
- **GCC 16.2.0 runtime in `xilinx\`** (nixpkgs build): `gcc-16.2.0.tar.xz` is the release; nixpkgs patches are not included.
- GitHub archives are generated on request; a later download can differ in bytes though the tree is the same. The two `git archive` files
  made here are reproducible from the commits.

## 9. Proposed changes (not applied)

### 9.1 `licenses/SOURCE-ARCHIVES.txt`, rows to add

```
yosys-6f53afa5d9ac-with-submodules.tar.gz  20029590  eb44240abfce872caaa610ba69e3de9a19d806ea0ecdf0db6ddfa3930199f462  Yosys (ISC) at 6f53afa5d9acff8d0baf911f39d5386f71d4c6da with all submodules at the commits recorded in that tree (abc c90f78e8, sv-elab 8911a6ca with fmt 1be298e1 and slang 545f88b2, boost_regex 2b3ac083, cxxopts 4bf61f08, fmt a00f82c6, slang 545f88b2, symfpu 5d5e5086, tomlplusplus a43ad378; list in SUBMODULES.txt inside). Made 2026-12-16 with git clone + submodule update --recursive + git archive per tree, combined deterministically (docs/research/measurements/licence/missing-sources-2026-12-16.md section 2). EXACT: yosys.exe embeds 8911a6ca and 545f88b2. Replaces yosys-6f53afa5d9ac.tar.gz (all its files are inside)
oss-cad-suite-build-2026-10-07-9d4239fe6d4b.tar.gz  778769  3e3f99529ff47270ec0b94830afe370903f0cb43b633437d30fa035588439de3  OSS CAD Suite build scripts (ISC), tag 2026-10-07 = commit 9d4239fe6d4b5784cde10918216209a6658d56d3 of https://github.com/YosysHQ/oss-cad-suite-build (git archive; commit id verified). The "scripts to control" the build of the suite's programs (GPL-3.0 s.1)
iverilog-633cc63a1a8f-oss-cad-suite-build-2026-10-07-windows.diff  12601  3bf1a663eb91bf5c804b1886fef0ac42e560136edc89f21f66127ed282dd015e  The edits default/scripts/iverilog.sh makes to six tracked Makefile.in files before configure (windows-x64), as a unified diff against iverilog-633cc63a1a8f.tar.gz; they explain the "-dirty" version string (inferred; not proved by a rebuild)
mingw-readline-8.3-2.fc43.src.rpm  3624244  ca5d194e19744ea9fceb486f679edccc42029d0d3466c4d5ef935a1dd9f99893  GNU Readline 8.3 (GPL-3.0-or-later) as built by Fedora. EXACT: libreadline8.dll SHA-256 9a8b0f17...bae9 = Koji digest in mingw64-readline-8.3-2.fc43 (2026-12-16). From https://kojipkgs.fedoraproject.org/packages/mingw-readline/8.3/2.fc43/src/; SHA-256 = Koji checksum (unsigned). Contains readline-8.3.tar.gz (savannah snapshot of tag 8.3), 2 Fedora patches, spec
mingw-tcl-8.6.15-3.fc43.src.rpm  7023187  e980b79c69f8adaf349b05471e420dd8aec9c58d229c5f05002f7cad9d6cf27c  Tcl 8.6.15 (TCL licence; no source duty) as built by Fedora. EXACT by hash (tcl86.dll 069d9af2...da16). Optional
mingw-libffi-3.5.1-2.fc43.src.rpm  1437907  e853479aa097a820b88bd72a5bc664a2647877cc479117bbc7720cabb0818246  libffi 3.5.1 (MIT; no source duty). EXACT by hash (libffi-8.dll 00eb744d...b326). Optional
mingw-zlib-1.3.2-1.fc43.src.rpm  1367338  bcc9310e082d0a1a3f0c09574d3b35972ff512ed1fca20f48743787fcf0fb7f3  zlib 1.3.2 (Zlib; no source duty). EXACT by hash (zlib1.dll 84e99809...d491). Optional
mingw-bzip2-1.0.8-16.fc43.src.rpm  834962  3bddf56e20702d37a36e0582300d78593ddc29e9f544c9b97450f7189c6fb197  bzip2 1.0.8 (bzip2 licence; no source duty). EXACT by hash (libbz2-1.dll 8de14c88...6ea7; imported by no shipped binary). Optional
mingw-winpthreads-13.0.0-2.fc43.src.rpm  10726812  399d395094093f931fab41619cded0fdbb49f06ca86eff8ead9c79e371a0c3ce  MinGW-w64 v13.0.0 winpthreads (MIT + BSD-3-Clause; no source duty). EXACT by hash (oss libwinpthread-1.dll ccbd0ad8...92c2). Optional
mcfgthread-v2.5-ga.1-061b185964d8.tar.gz  369382  1c07595026aa98c3e5b1a7b78345805de27f926635c85b213d5261246f61afd2  MCF Gthread 2.5 (LGPL-3.0-or-later with GCC Runtime Library Exception 3.1), for xilinx\libmcfgthread-2.dll. Tag v2.5-ga.1 = 061b185964d85198f577ba6d279d0cbd7f010d8a of https://github.com/lhmouse/mcfgthread. EXACT: NAR hash of the archive's tree = nixpkgs 81aaf405 pin sha256-vQiNWMWp...SUug=; the DLL equals the Nix store output. nixpkgs' build-time sed on meson.build (postPatch) is in nixpkgs, not in the archive
verilator-v5.054-bbb60a403932.tar.gz  7704757  8c55fcaa5df7004169c3e75fce97f3c63d7769a1eeb85db6045096de40a88ec6  Verilator 5.054 (LGPL-3.0-only OR Artistic-2.0; used under Artistic-2.0), tag v5.054 = commit bbb60a403932a9f695cb6ff001ceb73de6ad9234 of https://github.com/verilator/verilator; Standard Version source for Artistic-2.0 s.4/5. Commit id verified
```

Rows to change: `readline-8.3.tar.gz` and `.sig` → "GNU release, kept for reference; the build input is the SRPM above" (or remove: author's
choice). `abc-yosyshq-c90f78e87a8d.tar.gz` → may be removed (same commit inside the combined Yosys archive). `yosys-6f53afa5d9ac.tar.gz` →
remove (superseded). `iverilog-633cc63a1a8f.tar.gz` → replace "local changes … Could not verify" with "the suite's build edits are in
iverilog-633cc63a1a8f-oss-cad-suite-build-2026-10-07-windows.diff and the build scripts archive".

Size: the 11 files above add 54,078,655 B including the licence-texts folder (169,106 B); the five "Optional" SRPMs are 21,390,206 B of
that. Removing `yosys-6f53afa5d9ac.tar.gz` and `abc-yosyshq-c90f78e87a8d.tar.gz` saves 12,394,542 B. Note: `make-bundle.ps1` ships every
file of the folder; whether it also copies the `licence-texts-2026-12-16\` subfolder into `SOURCES\`: not checked. Its manifest check
recognises `.tar.gz|.tar.xz|.tar.bz2|.sig` only, so `.src.rpm` and `.diff` rows would not be checked (other agent's report, 3.5).

### 9.2 `SOURCE-OFFER.md` section 2 table (rows to replace or add; combine with the other agent's 4.2)

| Component in the bundle | Licence | Source archive in `SOURCES\` |
|---|---|---|
| Icarus Verilog (`iverilog.exe`, `vvp.exe`, `libvvp-1.dll`, `lib/ivl/`) | GPL-2.0 | `iverilog-633cc63a1a8f.tar.gz` (git `633cc63a…`) with the build edits `iverilog-633cc63a1a8f-oss-cad-suite-build-2026-10-07-windows.diff` |
| GNU Readline 8.3 (`libreadline8.dll`, Fedora `mingw64-readline-8.3-2.fc43`) | GPL-3.0 | `mingw-readline-8.3-2.fc43.src.rpm` |
| Yosys (`yosys.exe`, with its built-in slang frontend), ABC (`yosys-abc.exe`) | ISC; ABC notice; bundled libraries MIT/BSD/BSL-1.0 | `yosys-6f53afa5d9ac-with-submodules.tar.gz` (includes ABC `c90f78e8`) |
| Build scripts of the OSS CAD Suite build 20261007 | ISC | `oss-cad-suite-build-2026-10-07-9d4239fe6d4b.tar.gz` |
| MCF Gthread (`xilinx\libmcfgthread-2.dll`) | LGPL-3.0-or-later with the GCC Runtime Library Exception 3.1 | `mcfgthread-v2.5-ga.1-061b185964d8.tar.gz` |
| Verilator 5.054 (`verilator_bin.exe`, `share\verilator`) | Artistic-2.0 (chosen of LGPL-3.0-only OR Artistic-2.0) | `verilator-v5.054-bbb60a403932.tar.gz` |

Section 4 (LGPL replacement) should also name `libmcfgthread-2.dll`, loaded by `nextpnr-himbaechel.exe`, `libgcc_s_seh-1.dll`,
`libstdc++-6.dll` and two `libabsl_*` DLLs in `xilinx\` (dll-audit 2.1).
