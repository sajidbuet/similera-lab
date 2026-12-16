# R6 first pass: licences of the board data, the tools and the bundle (2026-12-03, this PC)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Task: first task of phase 1 (`docs/research/48-gui-roadmap.md` section 1; `43` OQ-2, OQ-10). Labels: [M] run here, output stored in `r6/`; [D: source] read; [I] inferred.
This is a **licence-field record, not a legal review**. The project licence itself is still not chosen by the author (`CLAUDE.md` section 3: MIT OR Apache-2.0 is the direction).

## 1. Board data (pin lists of the Nexys A7)
| Item | Finding | Evidence |
|---|---|---|
| MAVILERA repository (source of the board profile `src/hdl/boards/nexysa7.js`, branch `hdl/ds-8-nexys` of `C:\Research\pips-wt-ds8`) | Apache-2.0, copyright the author; the profile file says "Rights class: code" | [D: `C:\Research\pips-riscv-lab\LICENSE` and `NOTICE`; file header of `nexysa7.js`, commit 9ca6042] |
| Origin of the pins | Digilent's master XDC files, repository `Digilent/digilent-xdc`, commit `c8644a9fe31cc803789643124545d56b3bef4600` (as recorded in the file header, read there 2026-11-27) | [D: `nexysa7.js` header] |
| Licence of `Digilent/digilent-xdc` | **MIT**, `License.txt`, "Copyright (c) 2017 Digilent" | [M] GitHub licence API, `r6/digilent-xdc-license-api.json`; the file name is `License.txt` on the default branch (a `LICENSE` path returns 404 at the pinned commit as well: the file is not named `LICENSE`) |
| That the pinned commit carried the same licence | Not checked (the API reports the default branch). The XDC file of that commit was fetched (19,751 bytes, 200) and carries no per-file licence header | [M] fetch, output not stored |
| Verdict for the board profile | The data (pin names, I/O standards) comes from an MIT-licensed source and enters an Apache-2.0 project of the author: **reuse is permitted if the MIT copyright and permission notice is kept** (THIRD_PARTY.md entry "Digilent digilent-xdc, MIT, Copyright (c) 2017 Digilent"). Pin assignments of a commercial board are also facts of the board [I]. The Digilent Nexys A7 reference manual (active levels, section 9.1) is a document, not data copied here: **Could not verify** its terms; only facts are used, no text or figures |
| Photographs and drawings of the board | Not used (DEC-3: own vector drawing only) | spec CR6 |
**R6 status for GB-W2: cleared for pin data with the MIT notice.** The full Nexys A7 profile may be generated from the MAVILERA profile once `THIRD_PARTY.md` carries the entry (done in this branch's code step; the five pins of the first profile already come from the author's own `k1/led4/led4.xdc`).

## 2. Tools in the bundle (licence fields from each project's repository, GitHub licence API, 2026-12-03)
Stored output: `r6/tool-licences-api.txt` [M].
| Tool | Repository queried | Licence field | Notes |
|---|---|---|---|
| Yosys | YosysHQ/yosys | ISC (`COPYING`) | permissive |
| nextpnr (himbaechel) | YosysHQ/nextpnr | ISC (`COPYING`) | The **Xilinx** uarch binary of the bundle is the cross-built one (`measurements/k2`); that this exact source tree carries the same licence file is **not verified** (the API reports the upstream repository) |
| yosys-slang (`read_slang`) | povik/yosys-slang (the API redirects to `povik/sv-elab`) | ISC | slang itself (MIT) not checked |
| openFPGALoader | trabucayre/openFPGALoader | Apache-2.0 | |
| Icarus Verilog (`iverilog`, `vvp`) | steveicarus/iverilog | GPL-2.0 (`COPYING`) | **copyleft**: shipping the binaries in a bundle brings source-offer duties; the runtime library parts (LGPL) not checked; needs a decision before redistribution (OQ-11) |
| GTKWave | gtkwave/gtkwave | GPL-2.0 | same remark; not verified to start in the bundle |
| fpga-as (`fpga-assembler`) | lromor/fpga-assembler | Apache-2.0 | **repository identity not confirmed**: the build record (`k2/results.md`) says "upstream fpga-as 0.0.1" without a URL (the build input was a Nix store path); the match of the name is an inference [I] |
| Project X-Ray tool | f4pga/prjxray | ISC | the tool, not the database |
| Project X-Ray database | openXC7/prjxray-db | CC0-1.0 | **repository identity not confirmed**: the 185 MB database in the bundle came from the MAVILERA Nix install (`bundle/README.md`); which repository and revision is **Could not verify** |
| chip databases (`chipdb-xc7a100t.bin`, `chipdb-xc7a50t.bin`) | derived from the X-Ray database by nextpnr's tools | not checked | derived data: licence follows the source database and the generator; **Could not verify** |
| OSS CAD Suite build scripts | YosysHQ/oss-cad-suite-build | ISC | the **binary suite** has a per-component licence list: not read |
| libwdi (used by Zadig) | pbatard/libwdi | GPL-3.0 | Zadig's own repository was not found by that name (404): **Could not verify** the Zadig licence; Zadig is not bundled (the user runs it), and it must not be bundled before this is checked |
| WinUSB driver | Microsoft | not checked | OS component |
Consequences: (1) every tool except Icarus and GTKWave is permissive in its licence field; (2) the two GPL tools may be **run** by the GUI as separate programs, which is how a copyleft tool is normally used [I, not legal advice]; **redistributing them** inside a zip is a separate matter to decide; (3) the database and chip databases need their provenance confirmed before the bundle is published outside the author's own use; (4) `tools.json` (spec 9.9) now carries these fields with `licence_checked` true only for entries whose repository identity is confirmed.

## 3. Fonts and other assets named in earlier reports
The egui-polish README lists built-in fonts under OFL/Ubuntu licences: unchanged, still to review. The SIMILERA logo files are the author's own artwork (assets/logo/README.md).

## 4. Open items (new)
- OQ-11: **resolved by the author on 2026-12-03**: bundle Icarus Verilog unmodified, as a separate executable, with its licence text and a written source offer; **drop GTKWave** (our own waveform viewer replaces it).
- ~~Confirm the origin and licence of the Project X-Ray database~~: **done in the provenance pass** (`r6-provenance.md`, on branch `research/plan-gate-parallel`): the local copy is openXC7/prjxray-db by README and LICENSE hash, CC0-1.0; data files and revision not compared. Chip databases: licence not blocking (ISC tool, CC0 data [inferred]) but **no record of how they were made** (OQ-13: regenerate with recorded commands).
- ~~Confirm the repository of `fpga-as`~~: **done**: lromor/fpga-assembler (LICENSE byte-identical to the local source tree's), Apache-2.0; pinned commit Could not verify.
- **OQ-12 (Readline): resolved by the author on 2026-12-03:** `yosys.exe`, `yosys-abc.exe` and `libvvp-1.dll` import GNU Readline (`libreadline8.dll`, GPL-3.0); the suite ships no licence file for it. Decision: ship with GPL-3 notices and a written source offer (lab use); revisit before any wider public release (a rebuild without Readline was not tried). Contact for the offer: https://sajidlab.org (project page planned at https://sajidlab.org/similera; no GitHub link).
- **OQ-13 (chip databases): resolved by the author on 2026-12-03:** regenerate both once on this PC and record commands, versions, input hashes and SHA-256 values before bundling; **done** (see `chipdb-regeneration.md`): both regenerated files are byte-identical to the existing ones; upstream commits not pinned (Could not verify).
- **Update of section 2 (2026-12-03, provenance pass):** the table rows for fpga-as, the X-Ray database and the chip databases are superseded by `r6-provenance.md` section 2; the rows for Icarus Verilog and GTKWave stand, with GTKWave removed from the bundle.
