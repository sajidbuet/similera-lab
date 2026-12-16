# 57 Licence texts in the bundle compared with the official texts

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Decisions register item 2 ("compare first, then I review"). Written 2026-12-06. **Not legal advice.** This report only compares texts; it
does not judge whether a text is the right one for a component.

Labels: **[M]** compared here (command and files below), **[D]** a source says so, **[I]** inference.

## Method

- Copied texts: `C:\Research\similera-p1\licenses\` (read-only, as found on 2026-12-06).
- Official texts fetched on 2026-12-06 with `curl.exe -s -L` into `C:\Users\Sajid\.claude\jobs\b33bb67f\tmp\lic-official\` (not in the
  repository). All fetches returned HTTP 200 except `https://www.gnu.org/licenses/gcc-exception-3.1.txt` (HTTP 404, file discarded).
- Comparison script: `C:\Users\Sajid\.claude\jobs\b33bb67f\tmp\lic-scripts\cmp.py` and `cmp2.py` (Python, run with `-I`). Levels, in
  order: byte-identical; identical after CRLF to LF and stripping trailing whitespace and leading/trailing blank lines ("whitespace only");
  same word sequence ("wrapping only"); otherwise a word-level diff (`difflib.SequenceMatcher`) whose differing runs are quoted below.
- For the GCC exception the gnu.org page is HTML; tags were stripped and the text was cropped to the span from the copy's first four words
  to its last four words before the word diff.

## Results

SHA-256 values: first is the copied file as it is on disk now, second the official file as fetched.

| Licence | Copied file | Official source (read 2026-12-06) | SHA-256 copied / official | Result |
|---|---|---|---|---|
| GPL-3.0 | `GPL-3.0.txt` (35,821 B, CRLF) | https://www.gnu.org/licenses/gpl-3.0.txt (35,149 B) | `0b383d5a...e6b` / `3972dc97...986` | **Words differ [M]**: 4 URLs only (note 1) |
| GPL-2.0 | `GPL-2.0.txt` (18,342 B, CRLF) | https://www.gnu.org/licenses/old-licenses/gpl-2.0.txt (17,984 B) | `e55f40e9...31d` / `edaef632...3f6` | **Words differ [M]**: address, "Library"/"Lesser", example names (note 2) |
| GCC Runtime Library Exception 3.1 | `GCC-RUNTIME-LIBRARY-EXCEPTION-3.1.txt` (3,397 B) | https://www.gnu.org/licenses/gcc-exception-3.1.html (HTML, 15,747 B); also SPDX https://raw.githubusercontent.com/spdx/license-list-data/main/text/GCC-exception-3.1.txt (3,390 B) | `90077ba3...3fa6` / gnu.org `986a5e64...4523`, SPDX `7103d4f7...b960` | **Words differ [M]**: "(C)" vs "©" and one URL (gnu.org); one extra line (SPDX) (note 3) |
| CC0-1.0 | `CC0-1.0.txt` (7,048 B, LF) | https://creativecommons.org/publicdomain/zero/1.0/legalcode.txt (7,048 B) | `a2010f34...0499` / `a2010f34...0499` | **Byte-identical [M]** |
| MPL-2.0 | `MPL-2.0.txt` (16,727 B, LF) | https://www.mozilla.org/media/MPL/2.0/index.txt (16,726 B) | `66a3107d...5172` / `3f3d9e00...9b9d04` | **Whitespace only [M]**: one trailing space, line 38 of the copy |
| Apache-2.0 | `Apache-2.0.txt` (11,560 B, CRLF) | https://www.apache.org/licenses/LICENSE-2.0.txt (11,358 B, LF) | `3ddf9be5...40c5` / `cfc7749b...d523d30` | **Whitespace only [M]** (line endings) |
| BSL-1.0 | `Boost-1.0.txt` (1,361 B, CRLF) | https://www.boost.org/LICENSE_1_0.txt (1,338 B, LF) | `beb8e42e...5d6e` / `c9bff757...6ad566` | **Whitespace only [M]** (line endings) |
| RapidJSON (MIT + third-party notices) | `RapidJSON-license.txt` (5,209 B, CRLF) | https://raw.githubusercontent.com/Tencent/rapidjson/master/license.txt and `.../v1.1.0/license.txt` (both 5,152 B, same hash) | `55972017...0500` / `a140e5d4...1f32` | **Whitespace only [M]** (line endings), against master and tag v1.1.0. The revision used by fpga-as: Could not verify |
| zlib | `zlib.txt` (1,541 B) | https://raw.githubusercontent.com/madler/zlib/v1.2.8/README (5,185 B); also `.../v1.3.1/LICENSE`, `.../v1.3.1/README`, `.../master/LICENSE` | `4d16061f...0cec` / v1.2.8 README `53a466b5...59f9` | **Matches the tail of zlib 1.2.8's README [M]** (note 4); differs in words from current upstream (note 4). Version inside the shipped DLLs: Could not verify |
| bzip2 | `bzip2.txt` (1,943 B) | https://sourceware.org/git/?p=bzip2.git;a=blob_plain;f=LICENSE;hb=bzip2-1.0.6 (1,901 B); also `hb=HEAD` (1,896 B) | `ace87971...e931` / 1.0.6 `4919cfb1...7204`, HEAD `c6dbbf82...0f38a3` | **Whitespace only vs bzip2 1.0.6 [M]**; differs in words from HEAD (1.0.8) (note 5). Version inside the shipped DLLs: Could not verify |
| winpthreads | `winpthreads.txt` (2,940 B) | https://raw.githubusercontent.com/mingw-w64/mingw-w64/v14.0.0/mingw-w64-libraries/winpthreads/COPYING and `.../master/...` (both 2,883 B, same hash) | `1c8d2306...7f67` / `63263614...b177` | **Whitespace only [M]** (line endings). GitHub mirror of mingw-w64, not the SourceForge primary [D: URL]; version inside the shipped DLL: Could not verify |

Full hashes (copied / official):

- GPL-3.0: `0b383d5a63da644f628d99c33976ea6487ed89aaa59f0b3257992deac1171e6b` / `3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986`
- GPL-2.0: `e55f40e907647a4ae74b6f9cf10dd72ac9996c5d2b227d8e226e7154a85b531d` / `edaef632cbb643e4e7a221717a6c441a4c1a7c918e6e4d56debc3d8739b233f6`
- GCC exception: `90077ba306ee9d8ed966cab1b4abd69b6e728acf08777283cc50283cd9503fa6` / gnu.org HTML `986a5e64105f19e3e2ef1530fd1264b16807f8deadf56d6e826bbacf3edd4523`, SPDX `7103d4f7f7e2f8ce10d282a05e0689637f8d6d9ef7b399d808d1da313e69b960`
- CC0-1.0: `a2010f343487d3f7618affe54f789f5487602331c0a8d03f49e9a7c547cf0499` (both)
- MPL-2.0: `66a3107d5ad6a058aab753eaac2047ccb2ed0e39465dd0fe5844da3e300d5172` / `3f3d9e0024b1921b067d6f7f88deb4a60cbe7a78e76c64e3f1d7fc3b779b9d04`
- Apache-2.0: `3ddf9be5c28fe27dad143a5dc76eea25222ad1dd68934a047064e56ed2fa40c5` / `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`
- BSL-1.0: `beb8e42e9d6b4284e03304d05a81a0755200a965fc8d0a5e0aea1e84cf805d6e` / `c9bff75738922193e67fa726fa225535870d2aa1059f91452c411736284ad566`
- RapidJSON: `55972017b8f8bffee8922b5be4ba582ac401a3b70b5e62a4b8fbea56342b0500` / `a140e5d46fe734a1c78f1a3c3ef207871dd75648be71fdda8e309b23ab8b1f32`
- zlib: `4d16061ff8ada4ed068d9f84d90ff85e137f355956e2fa52546063fe185e0cec` / v1.2.8 README `53a466b504371dcdda1504c90d8121d4823921f03554c3526995fb2bae7159f9`
- bzip2: `ace879711aad0985482856336c66eb972c59b2b3268b4ba7cca1fa162c52e931` / 1.0.6 `4919cfb14a73cd64fcef67b107613970cf1659a09aa675dba31314f373bc7204`, HEAD `c6dbbf828498be844a89eaa3b84adbab3199e342eb5cb2ed2f0d4ba7ec0f38a3`
- winpthreads: `1c8d23063c3772b9435831410b31b51fef3d9cf2138a442dc367ef5d72239f67` / `63263614cdd29f2f93cba85e992f041b31f9fc7b4033692f31269489a8a1b177`

## Notes

1. **GPL-3.0 [M].** Same 5,644 words; the four differing words are URLs: `<http://fsf.org/>` vs `<https://fsf.org/>`;
   `<http://www.gnu.org/licenses/>.` vs `<https://www.gnu.org/licenses/>.` (twice, in "How to Apply These Terms");
   `<http://www.gnu.org/philosophy/why-not-lgpl.html>.` vs `<https://www.gnu.org/licenses/why-not-lgpl.html>.` (last paragraph).
   [I] The copy (GCC's `COPYING3`) is an earlier publication of the same text; when gnu.org changed the URLs: Could not verify.
2. **GPL-2.0 [M].** Differing runs (copy -> gnu.org):
   - copyright line: `Inc. 51 Franklin Street, Fifth Floor, Boston, MA 02110-1301 USA` -> `Inc., <https://fsf.org/>`;
   - Preamble: `covered by the GNU Library General Public License` -> `GNU Lesser General Public License`;
   - "How to Apply": `if not, write to the Free Software Foundation, Inc., 51 Franklin Street, Fifth Floor, Boston, MA 02110-1301 USA` ->
     `if not, see <https://www.gnu.org/licenses/>.`;
   - sample disclaimer: `<signature of Ty Coon>, ... Ty Coon, President of Vice` -> `Moe Ghoul` (twice);
   - last paragraph: `use the GNU Library General Public License` -> `GNU Lesser General Public License`.
   All differences are in the Preamble, the copyright line and the "How to Apply" appendix; the numbered terms 0 to 12 have the same words
   [M]. [I] The copy is an earlier revision of the GPL-2.0 text as published by the FSF; its date and which revision is "official" for a
   GPL-2.0 program: Could not verify. Not legal advice.
3. **GCC Runtime Library Exception 3.1 [M].** gnu.org has no `.txt` (HTTP 404); the HTML page was used. Against the HTML: `Copyright (C)`
   vs `Copyright ©` (HTML entity `&copy;`), and `<http://fsf.org/>` vs `< https://fsf.org/ >`; all other words of the exception are the
   same. Against SPDX: the SPDX text has one extra line after the heading, `General information:
   http://www.gnu.org/licenses/gcc-exception.html`; otherwise the same words.
4. **zlib [M].** The copy is word- and line-identical (after trailing-whitespace normalisation) to the last block of zlib 1.2.8's `README`,
   starting at the line after `Copyright notice:` (that heading word pair is not in the copy). Whether tag v1.2.8 also has a `LICENSE`
   file was not checked. The current upstream `LICENSE` (v1.3.1 and master) differs: `Copyright notice:` heading, `(C) 1995-2022` (v1.3.1) /
   `(C) 1995-2026` (master) instead of `1995-2013`, and it omits the two README paragraphs ("If you use the zlib library in a product..."
   and "If you redistribute modified sources..."). [I] The copy is the zlib 1.2.8 notice; whether the DLLs that ship contain zlib 1.2.8:
   Could not verify (`SOURCES.txt` already says so).
5. **bzip2 [M].** Whitespace-only match with the `LICENSE` at tag `bzip2-1.0.6` in the sourceware.org git (read 2026-12-06; that this
   repository is bzip2's upstream is assumed, not verified here [I]). Against HEAD (1.0.8): `1996-2010` -> `1996-2019`, `jseward@bzip.org` -> `jseward@acm.org`,
   `version 1.0.6 of 6 September 2010` -> `version 1.0.8 of 13 July 2019`. Version inside the shipped DLL: Could not verify.
6. **Hashes in `licenses/SOURCES.txt` no longer match five files on disk [M].** Apache-2.0, Boost-1.0 and RapidJSON are now CRLF (sizes
   11,560 / 1,361 / 5,209 B); their `SOURCES.txt` hashes (`cfc7749b...`, `c9bff757...`, `a140e5d4...`) equal the official LF files fetched
   today. CC0-1.0 and MPL-2.0 are now LF (7,048 / 16,727 B); converting them back to CRLF reproduces the `SOURCES.txt` hashes (`f4e7f373...`,
   `9303ea1c...`) exactly. [I] Git line-ending conversion (`core.autocrlf` is `true` in that checkout [M]) changed the bytes, as
   `SOURCES.txt` itself warns; the text is unchanged. The Eigen files in `licenses/eigen-3.4.1/` also differ in size from `SOURCES.txt`
   (e.g. `COPYING.MPL2` 17,099 B on disk vs 16,726 B listed) [M]; their texts were not compared here.
7. Not compared: the `egui-fonts/` and `eigen-3.4.1/` texts, and the files that `make-bundle.ps1` copies from the OSS CAD Suite's
   `license\` folder (`LICENSE.yosys`, `.abc`, `.yosys-slang-plugin`, `.iverilog`, `.openfpgaloader`, `.nextpnr`, `.libusb`, `.libftdi`)
   and from `-ProvenanceDir` (`LICENSE.fpga-as`).

## Licences named in NOTICES.md / SOURCE-OFFER.md without a text in `licenses/` [M]

Factual list; "in `licenses/`" means the repository folder `C:\Research\similera-p1\licenses\` (files and subfolders). Several of these
are supplied to the bundle from the OSS CAD Suite by `make-bundle.ps1` (lines 134-139), as NOTICES.md states; that is noted, not judged.

| Licence named | Where named | Text in `licenses/`? | Where NOTICES/the script says the text comes from |
|---|---|---|---|
| LGPL-2.1 (libusb) | NOTICES s.1; SOURCE-OFFER s.2, s.4 | No libusb LGPL-2.1 file. (`eigen-3.4.1/COPYING.LGPL` is headed "GNU LESSER GENERAL PUBLIC LICENSE Version 2.1" but is Eigen's file) | suite `LICENSE.libusb` |
| "GNU Library General Public License version 2" / LGPL-2 (libftdi1) | NOTICES s.1; SOURCE-OFFER s.2, s.4 ("LGPL texts in `LICENSES/`") | No | suite `LICENSE.libftdi`; whether it holds the full LGPL-2.0 text: Could not verify (not read) |
| GPL-2 with exception (libftdipp1) | NOTICES s.1; SOURCE-OFFER s.2 | GPL-2.0 text yes (`GPL-2.0.txt`); exception text no | suite `LICENSE.libftdi` |
| ISC (Yosys, yosys-slang, nextpnr) | NOTICES s.1, s.2; SOURCE-OFFER s.2, s.5 | No | suite `LICENSE.yosys`, `LICENSE.yosys-slang-plugin`, `LICENSE.nextpnr` |
| ABC (University of California permission notice) | NOTICES s.1; SOURCE-OFFER s.2 | No | suite `LICENSE.abc` |
| MIT (slang) | NOTICES s.1 | No | suite `LICENSE.yosys-slang-plugin` |
| MIT (Digilent pin data) | NOTICES s.2 | No file | quoted in full in NOTICES.md s.2 |
| Apache-2.0 `NOTICE` lines of fpga-as; fpga-as licence file | NOTICES s.1 | Apache-2.0 text yes; fpga-as `NOTICE`/COPYING no | `-ProvenanceDir\lromor-fpga-assembler__COPYING.txt` -> `LICENSE.fpga-as` |
| Abseil (DLLs shipped with fpga-as) | NOTICES s.1 (named as a component under the Apache-2.0 row; no separate licence stated) | No Abseil-specific file | Not stated |
| HIDAPI (`libhidapi.dll`) | NOTICES s.1, s.5; SOURCE-OFFER s.6 | No | licence Could not verify (already an open item) |

Licences named whose texts **are** in `licenses/`: GPL-3.0, GPL-2.0 (also for termcap's GPL-2.0-or-later), GCC exception 3.1, Apache-2.0
(SIMILERA, openFPGALoader, fpga-as), MPL-2.0 and Eigen's MPL/BSD/LGPL/MINPACK files, BSL-1.0, CC0-1.0, RapidJSON, zlib, bzip2,
winpthreads, and the font licences in `egui-fonts/` (Hack, UFL, OFL, MIT) [M: file names only; contents not compared].

## For the author

- [I] No copied text differs from the official one in its operative terms except as quoted in notes 1-3; zlib and bzip2 match older
  upstream releases (1.2.8 / 1.0.6), which fits their MinGW origin. Whether to replace GPL-2.0/GPL-3.0/GCC-exception copies with today's
  gnu.org versions, or to keep the toolchain's own copies, is the author's decision (not legal advice).
- [I] `SOURCES.txt` hashes would need re-recording (or the files re-normalised) for five files (note 6).
