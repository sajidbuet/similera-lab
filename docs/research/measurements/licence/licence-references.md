# Licence references and compatibility (feature/licence-notices, 2026-12-05)

Copyright (c) 2026 Sajid Muhaimin Choudhury. Not legal advice. [M] = measured here, [D] = documented by a file read, [I] = inferred.

## Decision (author, 2026-12-05)
Project licence **Apache-2.0 only**. GPL/LGPL source duties met by shipping source archives in the bundle (`SOURCES\`) plus a written offer as fallback (contact: link on https://sajidlab.org/similera/, to be added). Artwork and name: all rights reserved, outside Apache-2.0.

## Places in this branch that state the project licence [M]
| File | Now says |
|---|---|
| `LICENSE` (new), `NOTICE` (new) | Apache-2.0 text, identical to `licenses/Apache-2.0.txt` (SHA-256 cfc7749b...); NOTICE names the product, the copyright line, the artwork paragraph |
| `similera/core/Cargo.toml`, `similera/gui/Cargo.toml` | `license = "Apache-2.0"` |
| `README.md` (line 6 and the licence table row) | Apache-2.0 only |
| `CLAUDE.md` section 3 | Apache-2.0; source-header line "Licensed under the Apache License, Version 2.0." |
| `CHANGELOG.md` | Unreleased entry |
| `THIRD_PARTY.md` (header, regenerated table: 135 crates besides the two workspace crates) | project licence Apache-2.0 |
| `README-develop.md`, `assets/logo/README.md`, `NOTICES.md`, `SOURCE-OFFER.md` | updated |

## Statements NOT changed here (author's separate go; they were not edited because they are outside this branch's scope)
- `site/template.html` (main checkout, live at https://sajidlab.org/similera/): line 550 "What licence will it have? The plan is MIT OR Apache-2.0 ... not final." and line 444 "The bundle's notices are still being completed."; the licence column of the tools table (lines 434-444).
- `prompts/01-research.md` line 11 ("not chosen yet": historical stage prompt) and `concepts_brief.md` lines 93, 250 (historical).
- `docs/research/**` (reports; dated records, left as they are).
- App About box (`similera/gui/src/main.rs` around line 1769-1774): has no line for SIMILERA's own licence; suggested line: "SIMILERA is licensed under the Apache License 2.0. The name and artwork are not covered by that licence." The Tools view (`consoles.rs` lines 545-550) shows `ISC` for yosys: suggest "ISC (GPL-3.0 as distributed, with Readline)". Code change needs a product build: not done.

## Compatibility of the Rust dependencies with Apache-2.0 [M]
`cargo metadata --offline --filter-platform x86_64-pc-windows-gnu`: 135 crates in the resolved tree; all licence fields permit use in an Apache-2.0 program (MIT, Apache-2.0, Zlib, BSD, ISC, Unicode-3.0, 0BSD, OFL/Ubuntu fonts for embedded fonts). Only `self_cell 1.3.0` has a copyleft alternative (`Apache-2.0 OR GPL-2.0-only`): used under Apache-2.0. `accesskit_winit` is Apache-2.0 only. [I] Apache-2.0 is compatible with GPL-3.0 but not with GPL-2.0-only, which matters only if SIMILERA code were ever linked with such code: it is not (the GPL programs run as separate processes).
`similera/tools/gen-third-party-licenses.ps1` (new) collected the texts of the 116 crates linked into `similera.exe` (normal dependencies of `similera` and `similera-core`; 13 proc-macro crates skipped as compile-time only): 203 licence files, **88 distinct texts, 0 NOTICE files, 13 crates without any licence file** (accesskit, accesskit_consumer, accesskit_windows, accesskit_winit, ecolor, eframe, egui, egui_glow, egui-winit, emath, epaint, epaint_default_fonts, profiling): they are listed at the top of `THIRD_PARTY_LICENSES.txt` for manual handling. No text was invented.

## Licence texts fetched on 2026-12-05 (`licenses/SOURCES.txt` has bytes and SHA-256)
Apache-2.0, RapidJSON `license.txt`, Boost 1.0, Eigen 3.4.1 `COPYING.{README,MPL2,BSD,MINPACK,APACHE,LGPL,GPL}`. The exact request URLs and the Eigen tag were not recorded: re-fetch and compare the hashes. Eigen `COPYING.README` [D]: "primarily MPL2 ... Some files contain third-party code under BSD or LGPL"; `EIGEN_MPL2_ONLY` makes an LGPL include a compile error. [M] nextpnr's source and build do not define it; whether an LGPL file is actually compiled in: **Could not verify**.

## Source archives (`licenses/SOURCE-ARCHIVES.txt`)
9 archives plus 2 signatures; shipped total 121,245,435 bytes = 115.6 MiB (GCC source 101,056,276 bytes = 96.4 MiB; without it 19.3 MiB). Commit ids of the GitHub archives read with `git get-tar-commit-id` and equal the suite's revisions; Readline 8.3 and GCC 15.2.0 signatures checked against the GNU keyring (good); termcap has no published signature (404). Approximate: libftdi (release 1.5 instead of git 5c2c58e0, server timed out), GCC (15.2.0 vs Fedora MinGW 15.1.1/15.2.1), termcap (DLL identity). Not in the yosys-slang archive: submodules slang and fmt.