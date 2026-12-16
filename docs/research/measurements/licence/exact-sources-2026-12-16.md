Copyright (c) 2026 Sajid Muhaimin Choudhury.

# Exact sources for NOTICES.md section 5 item 5 (2026-12-16)

DRAFT for the author's review. Not legal advice. Proposal only: `NOTICES.md`, `SOURCE-OFFER.md` and `licenses/SOURCE-ARCHIVES.txt` were not edited.

Labels: **[M]** measured here (command and output below), **[D]** documented (a source says so; URL and date), **[I]** inferred.

Binaries examined (read-only): `C:\Research\similera-release\1.0.0-alpha.1\lab` (the alpha.1 Lab bundle) and `C:\Users\Sajid\AppData\Local\Programs\oss-cad-suite` (`VERSION` = `20261007`).

## 1. Summary

| Item 5 entry | Shipped file(s) | Exact build input (tie) | Exact source now in `C:\Research\third-party-sources` | Status |
|---|---|---|---|---|
| libftdi | `oss\bin\libftdi1.dll`, `libftdipp1.dll` (not shipped in lab: see 3.1) | Fedora package `mingw64-libftdi-1.5-2.fc43` (SHA-256 of the DLL equals Koji's file digest) [M] | `mingw-libftdi-1.5-2.fc43.src.rpm` | **Exact** |
| GCC runtime | `oss\bin\libgcc_s_seh-1.dll`, `oss\bin\libstdc++-6.dll` (and the same files in `oss\lib\ivl\`) | Fedora `mingw64-libgcc-15.2.1-2.fc43` and `mingw64-libstdc++-15.2.1-2.fc43`, from source RPM `mingw-gcc-15.2.1-2.fc43` (SHA-256 equal to Koji's digests) [M] | `mingw-gcc-15.2.1-2.fc43.src.rpm` | **Exact** |
| termcap | `oss\bin\libtermcap-0.dll` | Fedora `mingw64-termcap-1.3.1-39.fc43` (SHA-256 equal to Koji's digest) [M] | `mingw-termcap-1.3.1-39.fc43.src.rpm` | **Exact** |
| yosys-slang submodules | `oss\share\yosys\plugins\slang.so` | slang `545f88b2ed3a2d20325fbd17413af177a6bca72f` (string embedded in `slang.so`) [M]; fmt `1be298e1bd68957e4cd352e1f676f00e07dcfb57` (gitlink at yosys-slang `1582cc2d`) [D] | `slang-545f88b2ed3a.tar.gz`, `fmt-1be298e1bd68.tar.gz` | slang **exact**; fmt **exact by the gitlink** (no fmt id in the binary) |
| (new, found here) FetchContent dependencies of slang | compiled into `slang.so` (symbols `boost::re_detail_600…`, `toml::v3`) [M] | boost regex tag `boost-1.91.0` of `MikePopoloski/regex` = `2b3ac0834f31…`; toml++ tag `v3.4.0` = `30172438cee6…` [D] | `boost-regex-2b3ac0834f31.tar.gz`, `tomlplusplus-30172438cee6.tar.gz` | **Tag-level**: the binary carries no commit id; see 3.4 |

Key finding: the OSS CAD Suite's Windows packaging script copies **every DLL of the Fedora MinGW sysroot** into the suite's `lib\` folder (`scripts/package-windows.sh`, line `cp /usr/x86_64-w64-mingw32/sys-root/mingw/bin/*.dll lib/.`, read 2026-12-16 at the tag `2026-10-07`, commit `9d4239fe6d4b5784cde10918216209a6658d56d3`). libftdi, the GCC runtime, termcap and Readline are therefore **Fedora 43 packages**, not builds by the suite, and their corresponding source is the Fedora source RPM (upstream tarball + Fedora patches + spec), not the git revision named in the suite's `LICENSE.libftdi`.

## 2. Method and evidence

### 2.1 Build recipe of the suite [D]

- Tag `2026-10-07` of https://github.com/YosysHQ/oss-cad-suite-build points at `9d4239fe6d4b5784cde10918216209a6658d56d3` (`git ls-remote --tags`, 2026-12-16) [M].
- `docker/cross-windows-x64/Dockerfile` at that commit (read 2026-12-16): `FROM fedora:43`, `dnf install -y mingw64-gcc mingw64-gcc-c++ mingw64-libftdi … mingw64-readline …`; a later line edits `/usr/lib/gcc/x86_64-w64-mingw32/15.2.1/include/immintrin.h`, i.e. the image had GCC 15.2.1.
- `scripts/package-windows.sh` (same commit): copies `/usr/x86_64-w64-mingw32/sys-root/mingw/bin/*.dll` to `lib/`.
- `default/rules/utils.py` (same commit): `SourceLocation` `libftdi` = `git://developer.intra2net.com/libftdi`, `tags/v1.5`; `libusb` = `tags/v1.0.24`. There is no `default/scripts/utils.sh` in the tree, so the `utils` target appears not to build these libraries for Windows [I]; the `LICENSE.libftdi` line "checkout revision 5c2c58e0…" records the source the suite checked out for its licence file.
- `git ls-remote git://developer.intra2net.com/libftdi` (2026-12-16; the server answered this time) [M]: `refs/tags/v1.5^{}` = `5c2c58e03ea999534e8cb64906c8ae8b15536c30` (also `latest_release`). So the suite's revision is exactly the v1.5 tag; it is not the build input of the shipped DLL either way (see 2.2).

### 2.2 DLL hashes against Fedora's build system [M]

Location: the suite's copies are in `oss-cad-suite\lib\`; SIMILERA's bundle has them in `oss\bin\`; the SHA-256 values of both are equal (PowerShell `Get-FileHash`).

The Koji hub (https://koji.fedoraproject.org/kojihub, XML-RPC `getPackage`, `listBuilds`, `listRPMs`, `listRPMFiles`, `getRPMChecksums`, queried 2026-12-16 with a script in the session scratchpad) lists, for each file in each binary RPM, its SHA-256:

| Shipped file | bytes | SHA-256 (shipped = Koji file digest) | Koji RPM (build id) |
|---|---|---|---|
| `libftdi1.dll` | 138557 | `401dced6d0a4592250180276d2bd7282b14fc4ce38cc3b47baa53ae828790e8b` | `mingw64-libftdi-1.5-2.fc43` (build 2762181, 2025-07-25) |
| `libftdipp1.dll` (suite only, see 3.1) | 46669 | `7f9461dfa095b75582da9fc7ded4bb2aca82b4aa5b6725d8cd640e7d2ef6f1d4` | same |
| `libgcc_s_seh-1.dll` | 977681 | `8601abde8bcffd435233865553ea9f4175e6b07cc0e8c9d08f50ecebab98b019` | `mingw64-libgcc-15.2.1-2.fc43` (build 2792924, 2025-08-15) |
| `libstdc++-6.dll` | 26405150 | `29e4a7219d914fcdf296c07951280dd77bc284f0ad3eae052da32ac05264858e` | `mingw64-libstdc++-15.2.1-2.fc43` (build 2792924) |
| `libtermcap-0.dll` | 23173 | `400a4452231d5de692fa8c1a4000eb013f6cf99a836764f5b37eefc503e9671c` | `mingw64-termcap-1.3.1-39.fc43` (build 2762336, 2025-07-25) |
| `libreadline8.dll` (not item 5; see 3.2) | 316921 | `9a8b0f17791a91aa419d35d26d4bfea668b1163492fd65a98ae8431eac16bae9` | `mingw64-readline-8.3-2.fc43` (build 2762352); 8.3-1.fc43 has a different hash |

Consistent with the embedded compiler strings [M]: every one of these DLLs contains `GCC: (GNU) 15.1.1 20250521 (Fedora MinGW 15.1.1-1.fc43)`; `libgcc_s_seh-1.dll` additionally 146 times `GCC: (GNU) 15.2.1 20250808 (Fedora MinGW 15.2.1-2.fc43)`. `libftdi1.dll` contains the strings `1.5` and `unknown` (libftdi's version and snapshot strings; no git id). `libtermcap-0.dll` names `libtermcap-0.dll.debug` (Fedora's split debug info).

There is only one fc43 build each of `mingw-libftdi` and `mingw-termcap` in Koji, and two of `mingw-gcc` with 15.2.1 (only `15.2.1-2` matched).

### 2.3 Source RPMs downloaded [M]

URLs follow Koji's package layout; the file SHA-256 equals Koji's `getRPMChecksums` value for the unsigned copy (sigkey ""), and the size equals Koji's `size`.

| File | URL | bytes | SHA-256 |
|---|---|---|---|
| `mingw-gcc-15.2.1-2.fc43.src.rpm` | https://kojipkgs.fedoraproject.org/packages/mingw-gcc/15.2.1/2.fc43/src/mingw-gcc-15.2.1-2.fc43.src.rpm | 86840984 | `46970309da52f0b9fe62115a0904f3eefe7ebf97ea164a747b92ea830fe1a831` |
| `mingw-termcap-1.3.1-39.fc43.src.rpm` | https://kojipkgs.fedoraproject.org/packages/mingw-termcap/1.3.1/39.fc43/src/mingw-termcap-1.3.1-39.fc43.src.rpm | 461312 | `78be68ef23a1bca8d08a5524aa7c71a47be1387c4aee6770b1693e7b49874987` |
| `mingw-libftdi-1.5-2.fc43.src.rpm` | https://kojipkgs.fedoraproject.org/packages/mingw-libftdi/1.5/2.fc43/src/mingw-libftdi-1.5-2.fc43.src.rpm | 139422 | `29cbc7a65ccf61beef9df7b465d28127a257106b8e932caf81158008eda4d13c` |

Contents (`tar.exe -tvf`, bsdtar reads RPM) [M]:

- mingw-gcc: `gcc-15.2.1-20250808.tar.xz` (86737256 bytes; per the spec a `git archive` of GCC commit `f833458d29b4fa40ffce6cf3b37ab9a30a864901`, `%global DATE 20250808`), `0020-libgomp-Don-t-hard-code-MS-printf-attributes.patch`, `mingw-gcc_include-stdlib.patch`, `mingw-gcc.spec`. The GCC 15.2.0 release is not the input. Whether `f833458d…` is on gcc.gnu.org git: Could not verify (gitweb answered with a bot check; `github.com/gcc-mirror/gcc` returned HTTP 422, commit not found there). The SRPM itself carries the tarball, so this does not affect completeness.
- mingw-termcap: `termcap-1.3.1.tar.gz` — **byte-identical** to the existing `termcap-1.3.1.tar.gz` (SHA-256 `91a0e22e…9100`); `termcap-1.3.1-implicit.patch` (446 bytes); `mingw-termcap.spec` (Source0 `ftp://ftp.gnu.org/gnu/termcap/termcap-1.3.1.tar.gz`).
- mingw-libftdi: `libftdi1-1.5.tar.bz2` — **byte-identical** to the existing `libftdi1-1.5.tar.bz2` (SHA-256 `7c7091e9…b049`); four patches (`fix_pkgconfig_path`, `no-distutils`, `cmake-deps`, `swig-4.3`); `mingw-libftdi.spec`.

So the earlier libftdi and termcap archives were the right upstream tarballs; what they lacked were Fedora's patches and build scripts, which the SRPMs add.

### 2.4 yosys-slang and its dependencies

- `.gitmodules` and tree of https://github.com/povik/yosys-slang at `1582cc2d5bd199949669a1440a4c8947d713f842` (GitHub API, 2026-12-16) [D]: `third_party/slang` → `545f88b2ed3a2d20325fbd17413af177a6bca72f` (MikePopoloski/slang; that commit is tag `v12.0`), `third_party/fmt` → `1be298e1bd68957e4cd352e1f676f00e07dcfb57` (fmtlib/fmt; tag `12.2.0`). `third_party/hashlib` is in-tree (already in `yosys-slang-1582cc2d5bd1.tar.gz`). slang at `545f88b` has no `.gitmodules`.
- `slang.so` (15511273 bytes, SHA-256 `0387c7f6100e4b68e58b920968fbae687c22de80ef5b7a4cb17b6ae186352c6d`) contains the strings `1582cc2d5bd199949669a1440a4c8947d713f842` and `545f88b2ed3a2d20325fbd17413af177a6bca72f` [M] — yosys-slang's `version.h.in` defines `YOSYS_SLANG_REVISION` and `SLANG_REVISION`, filled by `git rev-parse HEAD` (`cmake/GitRevision.cmake`) [D]. This ties both commits to the shipped binary. `yosys.exe` contains `545f88b2…` as well [M] (why: not examined).
- fmt: yosys-slang's `CMakeLists.txt` declares `fmt` with `SOURCE_DIR third_party/fmt` before `add_subdirectory(third_party/slang)`; slang's own `FetchContent_Declare(fmt … GIT_TAG 12.2.0)` therefore does not override it (CMake keeps the first declaration) [I]. Both name the same commit (tag `12.2.0` = `1be298e1…`) [M, `git ls-remote`], and `slang.so` has `fmt::v12` symbols [M].
- slang's `external/CMakeLists.txt` at `545f88b` [D] also fetches at configure time: boost regex, `MikePopoloski/regex.git` tag `boost-1.91.0` (header-only, compiled in); toml++, `marzer/tomlplusplus.git` tag `v3.4.0` (unless a system package is found; the Dockerfile installs none [I]). `slang.so` has `boost::re_detail_600…` and `toml::v3` symbols [M]; the archives' `BOOST_RE_VERSION 600` and `TOML_LIB 3.4.0` are consistent [M]. The binary has no commit id for these two, and a tag could in principle be moved between 2026-10-07 and today: exact by tag, commit at build time Could not verify. Licences: Boost Software License 1.0 and MIT (no source duty; shipped for completeness). Neither is named in `NOTICES.md` today: their notices should be added (separate item).
- The suite's `yosys-slang-plugin.sh` edits `third_party/slang/source/util/OS.cpp` before the build (`sed 's/Windows.h/windows.h/g'`) [D]: a one-line build-time change; the script is public in the build repository at the tag.

GitHub archives downloaded [M] (commit id read back with `git get-tar-commit-id` from the decompressed tar; all four match):

| File | URL | bytes | SHA-256 |
|---|---|---|---|
| `slang-545f88b2ed3a.tar.gz` | https://github.com/MikePopoloski/slang/archive/545f88b2ed3a2d20325fbd17413af177a6bca72f.tar.gz | 2055249 | `2d424f4280c879daaf05a2e78efd6928c350cc3ac086da59b872a305a277f7b8` |
| `fmt-1be298e1bd68.tar.gz` | https://github.com/fmtlib/fmt/archive/1be298e1bd68957e4cd352e1f676f00e07dcfb57.tar.gz | 738793 | `d041f836d9b2a3c1c0fe3cce81ffe6a4a257028faa2f4af0dd20d7e58b493766` |
| `boost-regex-2b3ac0834f31.tar.gz` | https://github.com/MikePopoloski/regex/archive/2b3ac0834f31086c6e3c0e0ceb8516e427d5c39d.tar.gz | 514450 | `5674d9802e115d3ed12c9a1301716f7f0debabf46478449f1112e2a21e6eeecf` |
| `tomlplusplus-30172438cee6.tar.gz` | https://github.com/marzer/tomlplusplus/archive/30172438cee64926dc41fdd9c11fb3ba5b2ba9de.tar.gz | 1295179 | `291254ffe7f2433f90deef878d0d9335534a350a958ea23ecf511b7b2277bf7f` |

GitHub archives are generated on request; their bytes (and SHA-256) may differ on a later download although the tree is the same.

## 3. Side findings (outside item 5's list)

1. `libftdipp1.dll` is in the suite (`lib\`) but **not** in the alpha.1 Lab bundle [M]. `NOTICES.md` and `SOURCE-OFFER.md` name it as shipped; check which bundles carry it.
2. **Readline:** `libreadline8.dll` is Fedora's `mingw64-readline-8.3-2.fc43` [M, hash]. The shipped `readline-8.3.tar.gz` is GNU's release; Fedora's patches/spec are not shipped. Proposal: add `mingw-readline-8.3-2.fc43.src.rpm` (not downloaded: outside this task's list; Koji source RPM id 43592242, size 3624244 bytes). Until then Readline is "upstream release, Fedora patches not included".
3. **libusb:** `libusb-1.0.dll` (1152167 bytes, SHA-256 `1c9becfd6db21c4203701a98d2f08af72394855be4a0b5447eb14c35b600ac57`) is in the suite's `lib\` too, but Koji has no fc43 build of `mingw-libusbx` (only `1.0.24-13.fc42`, completed 2025-01-17, before GCC 15.2.1, whose string the DLL carries) [M]. Its origin is therefore not established; the manifest's "c6a35c5 (= tag v1.0.24) verified" verifies the archive, not the tie to the DLL. Could not verify; re-examine.
4. The Lab bundle also ships `xilinx\libgcc_s_seh-1.dll` (`GCC: (GNU) 16.2.0`) and `xilinx\libstdc++-6.dll`, and `mingw64\…\lib\` copies, from the MinGW-Builds 16.2.0 toolchain; these fall under the `gcc-16.2.0.tar.xz` row, not item 5.
5. `make-bundle.ps1` copies every file of `-SourcesDir` into `SOURCES\`, so the new files will ship automatically; its manifest check (line 227) only recognises `.tar.gz|.tar.xz|.tar.bz2|.sig` and would not check `.src.rpm` rows (proposal: add `src\.rpm`). `-ExcludeLargeSources` (over 50 MB) would now drop the GCC SRPM (86.8 MB). The superseded files (`gcc-15.2.0.tar.xz`, its `.sig`, `libftdi1-1.5.tar.bz2`, `termcap-1.3.1.tar.gz`) are still in the folder and would also ship until the author removes or moves them (not done here).

## 4. Proposed text

### 4.1 NOTICES.md section 5, item 5 (replacement)

> 5. **Exact sources (2026-12-16, `docs/research/measurements/licence/exact-sources-2026-12-16.md`):** libftdi, the GCC runtime DLLs and termcap are Fedora 43 MinGW packages copied by the OSS CAD Suite's packaging script; the shipped DLLs' SHA-256 equal Fedora Koji's file digests of `mingw64-libftdi-1.5-2.fc43`, `mingw64-libgcc`/`mingw64-libstdc++-15.2.1-2.fc43` and `mingw64-termcap-1.3.1-39.fc43`. `SOURCES\` now holds their Fedora source RPMs (upstream tarball, Fedora patches and spec). yosys-slang's submodules are shipped at the commits embedded in `slang.so` (slang `545f88b2`) and recorded by its gitlinks (fmt `1be298e1`); boost regex (`boost-1.91.0`) and toml++ (`v3.4.0`), fetched by slang's build and compiled in, are shipped at the commits of those tags (commit at build time: Could not verify). **Still open:** Readline (the DLL is Fedora's `mingw64-readline-8.3-2.fc43`; its source RPM is not yet in `SOURCES\`); libusb (origin of the DLL: Could not verify); Icarus "-dirty" build; exact upstream commits of the nextpnr and fpga-as sources (Could not verify); notices for boost regex (BSL-1.0) and toml++ (MIT) in section 1.

Also in section 1: the row "MinGW-w64 runtime DLLs" → "the versions inside the OSS CAD Suite DLLs: Fedora `mingw-gcc-15.2.1-2.fc43` (hash match, 2026-12-16)"; the Readline row's termcap clause → "`libtermcap-0.dll` = Fedora `mingw64-termcap-1.3.1-39.fc43` (hash match), source `SOURCES\mingw-termcap-1.3.1-39.fc43.src.rpm`".

### 4.2 SOURCE-OFFER.md section 2 table rows (replacements)

| Component in the bundle | Licence | Source archive in `SOURCES\` |
|---|---|---|
| GNU termcap (`libtermcap-0.dll`, Fedora `mingw64-termcap-1.3.1-39.fc43`) | GPL-2.0-or-later | `mingw-termcap-1.3.1-39.fc43.src.rpm` (GNU termcap 1.3.1 tarball, Fedora patch and spec) |
| Yosys (`yosys.exe`), ABC (`yosys-abc.exe`), yosys-slang (`slang.so`, with slang, fmt, boost regex and toml++ compiled in) | ISC, ABC permission notice, ISC; slang MIT, fmt MIT, boost regex BSL-1.0, toml++ MIT | `yosys-6f53afa5d9ac.tar.gz`, `abc-yosyshq-c90f78e87a8d.tar.gz`, `yosys-slang-1582cc2d5bd1.tar.gz`, `slang-545f88b2ed3a.tar.gz`, `fmt-1be298e1bd68.tar.gz`, `boost-regex-2b3ac0834f31.tar.gz`, `tomlplusplus-30172438cee6.tar.gz` |
| libftdi (`libftdi1.dll`, `libftdipp1.dll`; Fedora `mingw64-libftdi-1.5-2.fc43`) | LGPL-2 (C library); GPL-2 with exception (C++ wrapper), per `LICENSE.libftdi` | `mingw-libftdi-1.5-2.fc43.src.rpm` (libftdi 1.5 release tarball, Fedora patches and spec) |
| libgcc and libstdc++ (`libgcc_s_seh-1.dll`, `libstdc++-6.dll` in `oss\`; Fedora `mingw64-libgcc`/`mingw64-libstdc++-15.2.1-2.fc43`) | GPL-3.0 with the GCC Runtime Library Exception 3.1 | `mingw-gcc-15.2.1-2.fc43.src.rpm` (GCC snapshot `f833458d`, 2025-08-08, Fedora patches and spec) |

Add after the table: "A `.src.rpm` file is a Fedora source package; `tar -xf` (bsdtar, included in Windows 10 and later) or `rpm2cpio` unpacks it." [`tar.exe` reading it: measured here.]

### 4.3 licenses/SOURCE-ARCHIVES.txt (proposed changes)

Remove the rows `termcap-1.3.1.tar.gz`, `libftdi1-1.5.tar.bz2`, `gcc-15.2.0.tar.xz`, `gcc-15.2.0.tar.xz.sig` (their content is in the SRPMs, byte-identical for termcap and libftdi; GCC 15.2.0 is not the build input), and add:

```
mingw-termcap-1.3.1-39.fc43.src.rpm   461312      78be68ef23a1bca8d08a5524aa7c71a47be1387c4aee6770b1693e7b49874987  GNU termcap 1.3.1 (GPL-2.0-or-later) as built by Fedora, for libtermcap-0.dll. EXACT: the DLL's SHA-256 400a4452...e9671c equals Fedora Koji's digest of that file in mingw64-termcap-1.3.1-39.fc43 (checked 2026-12-16). From https://kojipkgs.fedoraproject.org/packages/mingw-termcap/1.3.1/39.fc43/src/; SHA-256 equals Koji's checksum of the unsigned SRPM. Contains termcap-1.3.1.tar.gz (identical to GNU's), termcap-1.3.1-implicit.patch, mingw-termcap.spec
mingw-libftdi-1.5-2.fc43.src.rpm      139422      29cbc7a65ccf61beef9df7b465d28127a257106b8e932caf81158008eda4d13c  libftdi 1.5 (libftdi1.dll LGPL-2; libftdipp1.dll GPL-2 with exception) as built by Fedora. EXACT: SHA-256 of libftdi1.dll (401dced6...790e8b) and libftdipp1.dll (7f9461df...6f1d4) equal Koji's digests in mingw64-libftdi-1.5-2.fc43 (2026-12-16). Contains libftdi1-1.5.tar.bz2 (identical to the release archive; release = git tag v1.5 = 5c2c58e0, the revision named in the suite's LICENSE.libftdi), 4 Fedora patches, mingw-libftdi.spec
mingw-gcc-15.2.1-2.fc43.src.rpm       86840984    46970309da52f0b9fe62115a0904f3eefe7ebf97ea164a747b92ea830fe1a831  GCC 15.2.1 snapshot 20250808 (git f833458d29b4fa40ffce6cf3b37ab9a30a864901 per the spec; libgcc and libstdc++: GPL-3.0 with the GCC Runtime Library Exception 3.1) as built by Fedora, for oss\bin\libgcc_s_seh-1.dll and libstdc++-6.dll. EXACT: their SHA-256 (8601abde...b019, 29e4a721...858e) equal Koji's digests in mingw64-libgcc / mingw64-libstdc++-15.2.1-2.fc43 (2026-12-16). Contains gcc-15.2.1-20250808.tar.xz, 2 Fedora patches, mingw-gcc.spec
slang-545f88b2ed3a.tar.gz             2055249     2d424f4280c879daaf05a2e78efd6928c350cc3ac086da59b872a305a277f7b8  slang (MIT), submodule third_party/slang of yosys-slang 1582cc2d; git 545f88b2ed3a2d20325fbd17413af177a6bca72f (tag v12.0) of https://github.com/MikePopoloski/slang. EXACT: slang.so embeds this commit id (SLANG_REVISION). GitHub archive; commit id verified with git get-tar-commit-id
fmt-1be298e1bd68.tar.gz               738793      d041f836d9b2a3c1c0fe3cce81ffe6a4a257028faa2f4af0dd20d7e58b493766  {fmt} (MIT), submodule third_party/fmt of yosys-slang 1582cc2d; git 1be298e1bd68957e4cd352e1f676f00e07dcfb57 (tag 12.2.0) of https://github.com/fmtlib/fmt. Tied by the gitlink of yosys-slang 1582cc2d (no fmt id in the binary; fmt::v12 symbols present). Commit id verified
boost-regex-2b3ac0834f31.tar.gz       514450      5674d9802e115d3ed12c9a1301716f7f0debabf46478449f1112e2a21e6eeecf  Boost.Regex (BSL-1.0), header-only, fetched by slang's CMake (MikePopoloski/regex tag boost-1.91.0 = 2b3ac0834f31086c6e3c0e0ceb8516e427d5c39d on 2026-12-16) and compiled into slang.so. Tag-level: the commit at build time is Could not verify. Commit id verified. Not a GPL/LGPL component (no source duty)
tomlplusplus-30172438cee6.tar.gz      1295179     291254ffe7f2433f90deef878d0d9335534a350a958ea23ecf511b7b2277bf7f  toml++ (MIT), fetched by slang's CMake (marzer/tomlplusplus tag v3.4.0 = 30172438cee64926dc41fdd9c11fb3ba5b2ba9de) and compiled into slang.so (toml::v3 symbols). Tag-level, as above. Commit id verified. No source duty
```

Change the `yosys-slang-1582cc2d5bd1.tar.gz` row's ending "Its submodules (slang, fmt) are NOT in the archive: not included" to "Its submodules are the separate archives slang-545f88b2ed3a and fmt-1be298e1bd68 below; slang.so embeds 1582cc2d and 545f88b2".

Totals (if the four superseded files are removed and the seven above added): 280,408,171 − 101,612,299 + 92,045,389 = **270,841,261 bytes (258.3 MiB)**. The large file is now `mingw-gcc-15.2.1-2.fc43.src.rpm` (86,840,984 bytes) instead of `gcc-15.2.0.tar.xz`.
