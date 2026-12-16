# Session 2 notes: GB-R1 (Reports) and GB-W2 (Pin Assignment), branch `feature/p2-reports`

Copyright (c) 2026 Sajid Muhaimin Choudhury. Labels: [M] measured on this PC (2026-12-03), [I] inferred.

## What exists
| Part | Files | What |
|---|---|---|
| Report model | `core/src/report.rs` | Yosys `stat`, nextpnr log, nextpnr `--report` JSON -> `RunReport` (cells, latches, utilisation, clocks with slack, critical paths with segments and source positions); Markdown, CSV and text exports; `rerun_paths` (runs the newest recorded nextpnr command again with `--report`); `cli` (`similera-cli report <project\|run> [--paths] [--format text\|md\|csv] [--out f]`) |
| Reports tab | `gui/src/ui_reports.rs` | tree (Summary, Synthesis, Implementation, Timing, Bitstream), bars, slack colour, critical-path table with click-to-source, Export Markdown/CSV (to `<project>/reports/`), Generate critical paths button |
| Board pack | `core/src/board.rs`, `boards/nexys_a7_100/board.json`, `boards/nexys_a7_50/board.json`, `boards/tools/make-board-json.ps1` | 9.13 board pack reader, 161 pins of each Nexys A7 file (Digilent `digilent-xdc`, MIT, commit `c8644a9f...`, file hashes match `board-data/xdc-hashes.txt`), `PinTable` (assign by name, checks `PIN-001/2/3`, XDC write, XDC read incl. `-dict`), `apply_xdc`, `similera-cli pins show\|check\|write` |
| Pin Assignment window | `gui/src/ui_pins.rs` | table of port bits against the board, dropdown with filter, Assign by name, Clear all, Reload from file, Write constraints |

## Hook lines in shared files (for the merge)
- `gui/src/main.rs`: `mod ui_pins; mod ui_reports;`; fields `rep: ui_reports::State`, `pins: ui_pins::State` in `Shell` (+ constructor); `Act::Pins` and its arm; a Flow Navigator item "Pin Assignment"; the `OutTab::Reports` arm calls `ui_reports::show` (the old `reports()` function is removed); `self.rep.reload(&self.proj.dir)` in `poll()` when a run is done; one line before `// toasts` calls `ui_pins::window`.
- `core/src/lib.rs`: `pub mod board; pub mod report;`. `core/src/cli.rs`: two dispatch lines (`"report"`, `"pins"`) and the usage text.
- Not touched: `flow.rs`, `exec.rs`, `runlog.rs`, `hw.rs`, `messages.rs`.

## Tests [M]
`cargo test -p similera-core` with the bundle: lib 72, cli_flow 2, hw_cli 7, messages_fixtures 5, mini_cpu 3, project_roundtrip 2, **report_pins_cli 5**, runlog_hazard3 2: all pass. `cargo test -p similera` 39 pass. New unit tests: report 10, board 10.
- Spec 4.7 acceptance (1): Fmax 391.54 vs 100 MHz PASS, **19** path segments, first routing row jumps to `led4.v:4`; hand-made `n_fail_report.json` gives FAIL and `NPR-001 fmax-fail` Important [test `failing_report_gives_fmax_fail`]. (2) the stamp is the last line of text, Markdown and CSV exports, also of an empty report.
- Spec 4.4 acceptance (2) PIN-001 once per unassigned bit and PIN-002 once per pin, (4) MINI-CPU auto-assignment equals the 21 `PACKAGE_PIN` lines of `mini_cpu.xdc`, (5) `board_pack_shape`.
- The slack formula of the spec (period of the target minus the summed segment delays) agrees with nextpnr's achieved Fmax: summed delays 2.554 ns (led4) and 6.440 ns (MINI-CPU) equal 1000/391.54 and 1000/155.28 [M].

## Real runs [M]
- `similera-cli build mini-cpu --to impl` then `report`: 155.28 MHz vs 100 MHz, slack +3.560 ns; `report --paths` produced `build/mini_board_top_report.json` (22 segments, sources `mini_alu.sv:13`).
- Real window (`similera-p2.exe`, title suffix `(p2-reports)`, real mouse messages): Reports tab, Timing section with critical-path table, click on a row with a source opened `mini_alu.sv` at the line; Pin Assignment window shows the 21 bits from the XDC; Clear all gives 21 `PIN-001`; Assign by name gives 21 assigned, no errors; Write constraints wrote a file whose pin table equals the original (`pins show` identical).
- Builds from the original and the GUI-written XDC: both **3,825,892 bytes**. The bitstream **hashes differ between two builds of the same original project** (SHA-256 `751EB82A...` vs `2A025E0F...`): the flow is not bit-for-bit reproducible, so only the size is a usable check [M].

## Deviations and decisions to confirm
1. **Name matching uses the vendor port name** (`base`: `LED`, `SW`, `BTNC`, `CPU_RESETN`), not the section heading (`group`). Spec 4.4 says "group `led` whose `index` is the bit".
2. **`dir` is derived by the generator** only where the section says it (switches, buttons, clock, reset in; LEDs, 7-segment out); 106 of 161 stay `not recorded`, so `PIN-003` fires only for the others' neighbours [I].
3. **New message IDs** (not in the 9.4 table): `PIN-004 pin-not-on-board` (Error) and `PIN-005 port-unknown` (Warning), both from reading an XDC.
4. **Export** writes `<project>/reports/<top>-report.md|csv` and shows the path in a toast; no file dialog.
5. `parse_ports` cannot tell `[0:0]` from a scalar; a one-bit vector port is written as a scalar.
6. **Drag and drop** onto the pins is not implemented (dropdown only).
7. `similera-cli report` and `pins` create no run folder (read-only commands); spec 2.1 says every command does.
8. Generated board packs lack `default_xdc`, `drawing` (both `null`, listed in `status.incomplete`); the 50T pack has `build_only` and no IDCODE (Could not verify).
9. The flow now passes `--report` (session 1); `rerun_paths` exists for runs made without it.

## Not verified
- A pin dropdown pick by real mouse (the popup was opened; the pick was not clicked); Reload from file; the "Generate critical paths" button by hand; Export buttons by hand (the export functions are unit tested through the CLI).
- Light theme of both windows; scales other than 175%; keyboard navigation; another PC.
- The 50T pack in a build (no 50T board; build-only claim from earlier K2 runs).
