# NOTICES.md / SOURCE-OFFER.md: what changed (2026-12-05, feature/licence-notices)

Copyright (c) 2026 Sajid Muhaimin Choudhury. Ready for author review: 2026-12-05. Both files keep their DRAFT banner.

## NOTICES.md
- Header: project licence Apache-2.0; project page https://sajidlab.org/similera/ is **live** (was "planned"); contact link https://sajidlab.org/similera/#contact (mailto link, me@sajid.bd; live since 2026-12-05, closed); open items must be closed before the bundle goes to anyone outside the author's own use, **including students of the author's lab**; pointers to `THIRD_PARTY_LICENSES.txt` and `SOURCES\`.
- Yosys, ABC, Icarus (`libvvp-1.dll`): stated plainly that `yosys.exe`, `yosys-abc.exe` and `libvvp-1.dll` import GNU Readline and **we treat them as combined works under GPL-3.0 terms** (inference, not legal advice); upstream ISC / ABC notice / GPL-2.0 licences stay listed; OQ-12 "revisit before any wider public release" kept; Yosys, ABC and Readline sources are in `SOURCES\`.
- Exact licence names from the suite's files (read 2026-12-05): ABC = the University of California permission notice in `LICENSE.abc` (no SPDX id in the file, none claimed; was "Berkeley-style"); libusb = LGPL-2.1 (file title); libftdi = `libftdi1` "GNU Library General Public License version 2", `ftdipp1` GPL-2 with an exception (was "LGPL-2"); HIDAPI = **no licence file in the suite: Could not verify** (was "BSD-style"; no `LICENSE.hidapi` exists).
- Eigen, Boost, RapidJSON rows: TO DOs replaced by the fetched texts; duplicated Eigen question removed from the open items.
- MinGW row: the sentence "The author confirms they match the DLLs that ship" became **TO DO (author): confirmation not given**.
- Section 4: artwork and name **all rights reserved**, not under Apache-2.0, may be shown with unmodified SIMILERA; same text in `assets/logo/README.md` and `NOTICE`.
- Section 5: rewritten as a numbered list of 12 open items (new items: contact link, HIDAPI, approximate sources, Rust crates without licence files, bundle size, live-site and About-box text, trademark).

## SOURCE-OFFER.md
Rewritten: Apache-2.0 for SIMILERA and "not modified GPL code"; source archives included under `SOURCES\` with a table of components, licences and archive names (Readline 8.3, libusb git c6a35c56, libftdi 1.5 approximate for git 5c2c58e0); Readline wording follows GPL-3.0 section 6a/6b as read in `licenses/GPL-3.0.txt` (not "by analogy"); written offer kept as fallback for three years (GPL-2.0 3(b), GPL-3.0 6(b)); LGPL replacement statement for libusb and libftdi; modified programs (nextpnr, fpga-as); contact wording as in NOTICES (https://sajidlab.org/similera/#contact, mailto link, me@sajid.bd).

## New open items (all in NOTICES.md section 5)
1. Contact link on the project page: **closed 2026-12-05** (Contact section with mailto link, deployed).
2. Author's confirmation of the licence texts against the DLLs; comparison of copied GPL/CC0/MPL texts with the official ones.
3. Eigen LGPL compiled in or not (Could not verify).
4. HIDAPI licence, version, source.
5. Approximate sources (libftdi, GCC, termcap), missing slang/fmt submodules, Icarus "-dirty".
6. 13 crates without licence files (list in `THIRD_PARTY_LICENSES.txt`).
7. Other suite DLLs and the suite's own terms as a distribution.
8. Readline revisit (OQ-12).
9. Bundle size +115.6 MiB (decide about the GCC archive).
10. Live-site text (`site/template.html` lines 444, 550) and About-box line: need the author's separate go.
11. Zadig; 12. trademark checks.