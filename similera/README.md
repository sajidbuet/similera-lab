# similera (phase 1 code, branch `feature/p1-core`)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Phase 1 of `docs/research/48-gui-roadmap.md`, written to `docs/research/43-gui-feature-specs.md` (v3). Authorised by the author on 2026-12-03 for this PC only, on a feature branch, never `main` (`CLAUDE.md` section 1). Shelved if the gate fails on ~12-14.

| Part | What |
|---|---|
| `core/` (`similera-core`) | library `similera_core` (no GUI crate) and `similera-cli`: flow runner, project model v1, messages (ids, four severities, pattern table), run folder with raw per-step logs and index, command records, bundle layout |
| `gui/` (`similera`) | the egui shell of `docs/research/measurements/gui/egui-polish` moved onto the library (flow, project, vcd come from the core); behaviour unchanged, the new messages are not yet shown (GB-M1 integration of `main.rs`) |

## Commands
```
cargo build --release                                   (both executables)
cargo test -p similera-core                             (set SIMILERA_BUNDLE to run the real-tool test)
similera-cli build <project-dir> [--to synth|impl|bit] [--bundle <dir>]
similera-cli simulate <project-dir>
similera-cli messages <log> --tool yosys|nextpnr|iverilog|vvp|ofl
similera-cli new <name> --template led4 --dir <parent>
```
Exit codes: 0 ok, 1 step failed, 2 usage or not implemented (`detect`, other templates), 3 tool missing, 4 reserved for `detect`.
Every build or simulate writes `<project>/runs/<id>/` (spec 9.8). `tests/fixtures/mini-cpu` is the default course-style fixture (original 8-bit CPU, `tests/mini_cpu.rs`; OQ-8: the SAP-1 book code is never committed, `tests/make-proj-sap1.ps1` only builds an optional ignored local work project); `tests/step_script.ps1 -Project <dir>` checks the generated step script.

## GUI status after the single-PC build-out, item 1 (2026-12-03)
- Ported from the prototype branches into `gui/`: logo animation (15 fps loop, 2x hover, click opens https://sajidlab.org), credit line, icon and logo assets (`assets/`, `build.rs` embeds the icon with `windres`), the waveform editor of `feature/wave-bus` (collapsible buses, per-bus radix, X and Z, grid, snap, PNG/SVG/clipboard export; `value4.rs` and `vcd.rs` now live in `similera-core`).
- Messages panel on `core::Msg` (`gui/src/msgview.rs`; filter logic and suppression keys in `core/src/messages.rs`): four severities (label "Important warning"), message ids, chips with counts (click hides or shows, double-click isolates), text filter, row click and Up/Down jump to `file:line`, right-click menu (suppress `ID/key`, copy, go to), suppression list saved as `suppress=` in `similera.proj`. Tool lines that match no pattern but are Warning or Error appear as `GEN-001` (deviation from spec 4.2, which keeps them in the log only).
- Flow settings come from `Cfg::from_project`; every GUI run writes `runs/<id>/`. The Log tab keeps up to 200,000 lines in memory and says so when it stops; the raw logs in the run folder are capped at 64 MB per step with a banner.
- Not yet: Consoles tab (Build Log, Tools, Runs), per-step log viewer, `log_ref` navigation, pin assignment, programmer, reports tree.
- Window title suffix for tests: `SIMILERA_TITLE_SUFFIX=(p1-core)`; `SIMILERA_EXPORT_DIR` bypasses the export file dialogs.