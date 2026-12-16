# GS-11 (Run history and log diff) and GS-7 (clock-period field): notes for the coordinator

Copyright (c) 2026 Sajid Muhaimin Choudhury. Branch `feature/gs11-gs7` (from `feature/p1-core` at `30f8c5c`). Labels: [M] measured on this PC
(Windows, release build), [D] read from the code, [I] inferred.

## What exists
- **`core/src/rundiff.rs`** (GS-11): `run_infos` (status, step, rc, start, seconds, Keep, verbosity level, device pack id), `dir_size`, `mask`,
  `diff_lines` (own Myers diff), `diff_text`, `diff_runs`, `set_keep`, `delete_run`, `keep_setting`, `similera-cli runs list|diff|keep|rm`.
- **`core/src/runlog.rs`**: `is_keep` (the `.keep` marker file or `"keep": true` in run.json) and `set_keep` (writes both); `prune` uses `is_keep`.
- **`gui/src/runs_view.rs`**: Consoles > Runs: sortable list, two runs chosen with the check boxes, Compare (on a thread), per-step tabs with +/- counts,
  "Only differences" (off: two same lines around each change), a click on a line opens it in the Build Log, Keep / Keep off, Delete (asks first,
  skips Keep runs with RUN-003), Open log, Open folder.
- **`core/src/clockcfg.rs`** (GS-7): `parse_clocks`, `set_period`, `parse_input`, `target_line`, `guess_clock_port`, `CLK-001..003`.
- **`gui/src/clock_card.rs`**: the field in Settings > Flow (value, ns / MHz, Apply or Enter, the target line, the refusal text).

## Rules chosen
- **Masking** (`rundiff::mask`, no regex): `<RUN>` run ids (`20261204-101502`, `-2` suffix), `<DATE>`, `<TIME>`, `<DUR>` (a number with `s`, `sec`, `secs`,
  `seconds`, `ms`, attached or in the next word; `ns` and `MHz` are content and stay), `<TMP>` (an absolute path in a temporary folder or in a run
  folder), the tail of Yosys' `Logfile hash:` and `CPU: user` lines, and the Yosys `-t` prefix `[00000.000049] ` at the start of a line.
- **Diff caps:** 300,000 lines per side and step (above: the step is skipped, RUN-001, never truncated silently); exact up to 2,000 edited lines
  in the part that differs after the equal beginning and end are cut off, above that "all removed, all added" and the step is marked `coarse`.
  Memory of the exact diff is about 16 MB at the cap [D: trace of the edit graph, 2d+1 values per round].
- **Step pairing:** by tool and by the order of that tool in the run (A's second `yosys` with B's second).
- **Retention:** `runs_keep` (project key in `similera.proj`, 1 to 1000, default 20) is read by `flow::Cfg::base`; `prune` keeps the newest N and
  never deletes a Keep run, so with Keep runs among the oldest more than N folders can remain (the existing semantics, kept).
- **Clock:** the field edits the XDC `create_clock` line only (probe P5: the XDC value wins over `--freq`). One clock: the period is rewritten and a
  `-waveform {a b}` is scaled by the same factor; the same value as now changes nothing (`10.000` stays `10.000`); no clock and a known port (from the top
  module by the usual names): `create_clock -period P -name sys_clk -waveform {0 P/2} [get_ports <port>]` is appended; several clocks: refused
  (CLK-001) with a list. LF or CRLF is kept. A period outside 1 to 10,000 ns (1000 to 0.1 MHz) is refused (CLK-002).

## Measured
- [M] Real led4 runs (`similera-cli build --to synth`, three runs): two Normal runs of 1,139 Yosys lines compare as **identical after masking**;
  a Normal and a Verbose run (Yosys `-t`) are **identical after the prefix is stripped** (before the strip: all 1,135 lines differed, coarse).
- [M] `similera-cli runs` no longer panics when the reader closes the pipe (`runs diff ... | Select-Object -First 14` panicked before).
- [M] GS-7 acceptance with the real tools (`core/tests/clock_field.rs`): led4 built to implementation at 100 MHz and at 200 MHz: the target in the
  nextpnr log (`PASS at 100.00 MHz`, `... 200.00 MHz`) equals the field. 42 s for both builds.
- [M] Tests (`SIMILERA_BUNDLE` set, release): see the report; new: rundiff 10 unit + 7 integration, clockcfg 11 unit + 3 integration, GUI `runs_view` 3 and
  `clock_card` 2 (headless egui).
- [M] Real input in the real window (`tools/verify-gs11-gs7.ps1`, own window titled `(gs11-gs7)`, private settings folder, three real runs): 28 of 28 rows,
  results in `docs/research/measurements/gui-specs/gs11-gs7/verify-gs11-gs7-results.md`:
  real clicks on two check boxes choose two runs, Compare, "identical after masking", a line injected into one log shows as exactly one added line,
  a click on a diff line opens the Build Log, Keep (the `.keep` file), Delete asks, a Keep run is skipped (RUN-003), Keep off then Delete removes the folder;
  Settings > Flow shows `100.0` for 10 ns, typing `200` and Apply writes `create_clock -period 5.0 [get_ports clk]` and leaves the other 10 lines alone,
  `abc` gives CLK-002 and leaves the file alone.
- The Reports tab already shows the target next to Fmax (`ui_reports.rs`: `{achieved} MHz vs {target} MHz target`), so nothing new was needed there.

## main.rs hunks (for the merge; `main.rs` is owned by another session)
1. `mod clock_card;` and `mod runs_view;` (next to `mod msgview;`).
2. `Shell` field `clock: clock_card::ClockCard` and `clock: Default::default()` in `Shell::new`.
3. Settings > Flow (page 5), before the "Project" row: the card (`self.s.clock.show(...)`), storing `o.new_text` into `proj.docs[i].text`, `save_all()`, `invalidate()`,
   a toast, and `o.msg` pushed to `msgs`.
4. Test hook `clock:<value> [ns|mhz]` in the inject handler, and `clock[...]` appended to the state text (`self.clock.state_line()`).
Other files touched: `consoles.rs` (the Runs sub-tab calls `RunsState`; hooks `con:rsel|rselnew|rdiff|rback|rstep|rall|rkeep|rdel`; the state line carries `rv[...]`),
`core/src/cli.rs` (one match arm and one usage line), `core/src/lib.rs` (two modules), `core/src/flow.rs` (one line: `keep_runs` from `runs_keep`),
`core/src/board.rs` (`CLOCK_ALIASES` is `pub`), `core/src/explain.rs` (the drift test lists `rundiff.rs`, `clockcfg.rs` and their rows), `core/explanations.md` (6 entries).

## Spec rows to update (43)
- 9.4 message table: `RUN-001` diff-too-large (Warning), `RUN-002` run-not-found (Error), `RUN-003` keep-protected (Warning); `CLK-001` several-clocks,
  `CLK-002` value-invalid, `CLK-003` no-clock-found (all Error). The explanations are in `explanations.md`.
- GS-11 row: done (core, CLI, GUI); the acceptance "two runs differing by one injected warning show exactly that line added; identical runs show none; the cap
  deletes only runs beyond 20 and never a Keep run" is in `core/tests/rundiff.rs`. Note the masking list and the two caps above, and that a Normal and a Verbose run compare
  as identical for Yosys.
- GS-7 row: done; acceptance in `core/tests/clock_field.rs`. Note "the same value is a no-op", "several clocks are refused", the port guess, and that the field edits the XDC only.
- 9.1 keys: `runs_keep`. 9.2 module table: `rundiff.rs`, `clockcfg.rs`, `runs_view.rs`, `clock_card.rs`. CLI: `runs list|diff|keep|rm` with exit codes
  (diff: 0 identical, 1 differences, 2 usage or no such run; rm: 3 for a Keep run).
- 48: GS-7 1.0 and GS-11 2.0 days are done: remaining Should falls by 3.0.

## Not verified
- The Runs tab in other themes by eye (only dark was looked at), other scales, and the window at 1024x600.
- A diff of two large logs in the window (Hazard3's 14,319 lines) was not run; the 300,000-line cap and the 2,000-edit cap are tested on made-up logs only.
- `Open folder` (it starts `explorer.exe` with the run folder; not clicked) and `Open log` by hand.
- The retention setting through the GUI: `runs_keep` is read from the file only; there is no field for it (the Runs tab says where the key is).
- GS-7: a project with several clocks or no constraints file in the window (covered by unit and headless tests), the Enter key in the field (Apply was clicked), the
  `ps`/`MHz` conversion for values with a comma by hand.
- Held Ctrl or Shift keys, a lab PC, another PC.
