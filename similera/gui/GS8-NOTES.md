# GS-8 Report tree and export: notes for the coordinator (2026-12-04)

Copyright (c) 2026 Sajid Muhaimin Choudhury. Labels: [M] measured here (command and output stored or reproducible), [D] documented (file read), [I] inferred.
Branch `feature/p1-core`, worktree `C:\Research\similera-p1`. Commits: `638eae4` (1, core), `625a621` (2, acceptance tests), `c4c12a2` (3, Reports tab); this file,
`tools/verify-gs8.ps1` and the one-line debug hook `reports_impl` in `main.rs` are in the fourth commit. `main` untouched. Spec docs are not edited here (the coordinator folds this into row 12 of 43 section 5 and 5.3).

## What was missing and what is built (row 12: "I/O bank use not seen")
- **Where bank use can come from [M probe]:** the nextpnr `--report` JSON `utilization` has the counts `PAD` (21 used of 630 for MINI-CPU, the pad sites of the
  *whole device*), `IOB33_INBUF_EN` 5 and `IOB33_OUTBUF` 16, but **no bank**. The nextpnr log names the pad *tile* (`X0Y121/IOB_X0Y1.IOB33M.PAD`), not the bank.
  The board pack (`boards/nexys_a7_100/board.json`) records `pin`, `std` and `dir` per resource, **no bank**. The place that has the bank is the X-Ray package
  file `data/prjxray-db/artix7/<part>/package_pins.csv` (`pin,bank,site,tile,pin_function`; 212 rows for `xc7a100tcsg324-1`), which is in the trimmed default
  bundle too (the `xc7a100t` packages are kept) [M: present in `similera-bundle-rc1`].
- **Built:** `report::parse_package_pins`, `report::io_use(xdc, package rows, part)` (uses `board::read_xdc`, which reads the plain and the `-dict` XDC forms) and
  `report::load_with(path, prjxray)`; `report::load(path)` finds the X-Ray folder in the bundle (`SIMILERA_BUNDLE` or next to the program). `RunReport.io:
  Option<IoUse>` holds, per bank: pins used, user I/O pins the package has in that bank, the distinct I/O standards, the pin names; plus the number of assigned pins,
  pins missing from the package file, and assigned pins without an `IOSTANDARD`. Where a piece is missing (no constraints file, no bundle, no package file) the
  reason is a **note** and `io` is `None`: nothing is guessed. A folder with only build outputs (no sources) gets no table and no note.
- **Advisory:** a bank whose `IOSTANDARD` names imply more than one supply voltage (`LVCMOS33`/`LVTTL` 3.3 V, `LVCMOS25`, `LVCMOS18`, `LVCMOS15`, `LVCMOS12`) is marked
  "more than one supply voltage in one bank" in the exports and the tab. It comes from the standard *names* only; standards whose name gives no voltage (`LVDS_25`,
  reference-voltage standards) are never guessed and never flagged. That a 7-series bank has a single VCCO is general knowledge, not checked against a Xilinx
  document here [I].
- **Exports:** the text, Markdown (`### I/O banks` table: Bank, Pins used, I/O pins in package, I/O standards, Note) and CSV (`io_bank,<bank>,<used>,<in package>,<standards>,<note>`)
  carry the table, plus the line "N pins assigned; nextpnr placed M of P pads (pad sites of the whole device, not of the package)". The stamp
  `Estimates, not vendor timing.` is still the last line of each text export (a test).
- **Reports tab:** the Implementation page has "I/O BANKS": one bar row per bank (`bank 14   15 / 50   LVCMOS33`), amber when mixed, the pads line, and the reason in
  a note when no table can be made. The Implementation dot in the tree turns amber for a mixed-voltage bank.

## Measured [M]
- **MINI-CPU, real `similera-cli build` of 2026-12-04** (15.1 s; bitstream 3,825,892 bytes; fixtures stored under `core/tests/fixtures/report/mini-cpu-*`):
  banks **14: 15 pins, 15: 5 pins, 35: 1 pin** (all `LVCMOS33`; each bank has 50 user I/O pins in the package) = **21 pins = the 21 pads nextpnr placed** = the 21
  `PACKAGE_PIN` lines of `mini_cpu.xdc`. Clock `E3` is the one pin in bank 35 (package file: `E3,35,...IO_L12P_T1_MRCC_35`).
- **Acceptance of row 12 with MINI-CPU in place of SAP-1** (`core/tests/report_gs8.rs` and the report unit tests): the sum of the `LUT1` to `LUT6` rows of the
  Markdown export (9 + 15 + 4 + 15 + 1 + 36 = **80**) equals a separate line scan of `stat.txt`; the Markdown Timing row carries the **last** `Max frequency` line of the nextpnr
  log (**155.28 MHz**; the log prints 167.53 after placement and 155.28 twice after routing); the JSON and the log agree; the bank table covers the pads; the stamp is
  the last line of the text, Markdown and CSV exports. The tool test runs a real build when `SIMILERA_BUNDLE` is set and prints `skipped` otherwise.
- **Not the same number as Yosys:** nextpnr's `SLICE_LUTX` is **265** for MINI-CPU against 80 LUT cells in `stat.txt` (the sites also hold the carry chains, muxes, the
  `RAM32M`, inverters, route-throughs: **not analysed**). The row's old wording "LUT count equals `stat.txt`" holds for the Yosys cell count in the export, not for
  `SLICE_LUTX`; the acceptance text should say so.
- **Tests:** report unit tests 17 (7 new); `report_gs8.rs` 2; `ui_reports` headless egui tests 4 (the bank table is painted, a mixed-voltage bank is marked, missing data says
  why, the empty state names Generate Bitstream and F8). **Whole workspace** `cargo test --workspace --release` with `SIMILERA_BUNDLE` set (a separate `CARGO_TARGET_DIR`, MinGW on PATH): 95 GUI unit tests, 151 core
  library tests and every integration suite pass (cli_flow 2, doctor_cli 4, gs3_delay 5, hw_cli 8, lint_cli 8, messages_fixtures 5, mini_cpu 3, new_project_cli 5, pack_resolver 4,
  project_roundtrip 2, report_gs8 2, report_pins_cli 5, runlog_hazard3 2, simnet 1, templates_tools 1, verbosity_cli 3), 325 s, other programs running [M].
  The tool-backed tests ran (the bundle was the scratchpad copy `similera-bundle`, not the trimmed rc1 bundle).

## Small polish in the Reports tab
- Critical paths are listed **worst slack first** (a stable sort; paths with no known target keep nextpnr's order). A unit test.
- Hover tooltip on every critical-path step: the full net name, both cells and every source position (tool-library files marked); the row text stays shortened to 46 characters.
- Empty state: "No report yet" now names Run Generate Bitstream (F8) for a full report, or Synthesis and Implementation, and Reload.
- Colours come from the theme palette as before (`p.accent`, `p.warn`, `p.dim`); the new rows add no new colour.

## Not verified
- **The real window.** The new page was not looked at in the running app: `tools/verify-gs8.ps1` (a new capture script that starts the app on a project with the
  debug hook `reports_impl` and saves PrintWindow captures) gave **blank (white) captures** on this desktop session in every try (two themes, six tries each, flags 0 to 3,
  after Bring-Front); the same capture code worked in earlier sessions, so the cause is the state of the current desktop session, not the page [I]. The painted
  content is checked by the four headless egui tests instead. No GUI exe was relaunched for this reason.
- The hover tooltip of a path step, other themes by eye, other scales, a lab PC; the bank table for a part other than `xc7a100tcsg324-1` (50T: its package file is not in
  the default bundle: the table then says why); a project whose constraints file names pins of another package (reported as "not in the package file").

## Spec rows to update
- 43 section 5 row 12 and 5.3 row 12 (GS-8): **done** except the acceptance wording (see "Not the same number as Yosys"); credit 2.5, remaining 0.
- Section 4.7 (reports): the I/O bank table, its sources (constraints file + X-Ray `package_pins.csv`), the advisory and the notes; `RunReport.io`.
- 9.4: no new message ids were added (the table adds notes, not messages).
- `README-develop.md`: `tools/verify-gs8.ps1` and its blank-capture caveat.

## Open questions (defaults)
1. Should the Summary page also show the pads line and the banks in one row each? Default: no (the Implementation page is enough).
2. Should a mixed-voltage bank also post a message (an `Important warning` in Messages)? Default: no; the advisory is in the report only, because a lab design
   may be wrong on purpose and the flow must not nag.
3. Bank data for the 50T (optional pack): the package file `xc7a50tcsg324-1/package_pins.csv` comes with the optional 50T data. Default: yes, no extra work.
