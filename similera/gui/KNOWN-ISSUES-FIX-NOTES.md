# Known issues fixed before the 23:00 regression of 2026-12-04

Copyright (c) 2026 Sajid Muhaimin Choudhury. Labels: [M] measured here (command and result stored), [I] inferred.
Branch `feature/p1-core`; worktree `C:\Research\similera-p1`; own build folder `C:\Research\similera-p1-target-fix`. Tests ran with
`SIMILERA_BUNDLE` = the default (trimmed, no 50T chip database) rc.2b bundle unless stated. Nothing touched `main`, the regression checkout
(`C:\Research\similera-reg`), its tasks or logs, or the clipboard test (the author said to skip it for now).

## 1. Closed pipe (OQ-43) — commit `562fc3a`
- **Problem:** `similera-cli runs list | Select-Object -First 1` ended with a Rust panic (exit 101): `println!` panics when the reader of the pipe has gone.
- **Fix:** `cli::install_pipe_guard()` (called first in `bin/similera-cli.rs`) installs a panic hook: a panic whose text is `failed printing to stdout/stderr`
  ends the process quietly with **exit 141** (`cli::BROKEN_PIPE_EXIT`, 128 + SIGPIPE 13, the Unix convention); every other panic keeps the default report.
  One hook covers every command, because they all print with `println!`/`eprintln!`.
- **Tests** (`core/tests/cli_pipe.rs`, [M]): the CLI is spawned with stdout piped and the read end dropped at once, 3 times each for `explain --list`,
  `packs list`, `data list`, `runs list --project <dir>`, `messages`, an unknown command and (bundle set) `doctor --json --no-board`: no `panicked` in stderr,
  never exit 101, at least one exit 141; plus a unit test of the classifier. The whole core crate: 26 suites passed, 0 failed (before the later items).
- **Limits:** a command that has already finished all its output before the reader leaves exits with its own code; 141 is not a Windows convention.

## 2. Accessible names for painted clickable widgets — commit `3725117`
- **Audit:** every `Sense::click()` / `ui.interact` site in `gui/src` was compared with the `a11y::name/selected` calls. Unnamed clickables found and named:
  Build Log lines (`consoles.rs`), message rows (`msgview.rs`), Runs diff step tabs and diff lines (`runs_view.rs`), critical-path steps (`ui_reports.rs`),
  the waveform signal-name column and the waveform canvas, and the wave `tool_toggle` buttons (`wave.rs`). The others (ribbon items, strip tabs, schematic
  tools and minimap, Settings categories, wave glyph buttons, wizard cards and chips) already had names.
- **`a11y::lazy`:** the label is built only when the accessibility tree asks (rows are drawn by the hundred).
- **Checker** (`a11y::testing`): runs a surface for 3 frames with AccessKit on and lists the nodes that have a Click action and an empty label.
  Tests [M]: a self-test (an unnamed painted clickable is reported; named and lazy ones are not), the message list (all message rows and info buttons named),
  the wave toolbar toggles and chips. GUI crate: 199 tests passed.
- **Not covered by a test:** the other surfaces (Build Log, Runs, Reports, wave canvas) are named in code but have no accessibility-tree test; the checker
  is ready for them (`run_surface` + `unnamed_clickables`).

## 3. Shift+Tab in the schematic canvas — commit `580a40d`
- **Problem:** in the real window Shift+Tab went forward (10 -> 12 -> 8) while the headless test passed.
- **Finding [M]:** the direction was read from the window's Shift state only (`i.modifiers.shift`). A Tab key event that carries Shift itself but whose
  `ModifiersChanged` has not arrived (the headless test always sent that first) went **forward**: the new test `shift_tab_from_the_key_event_alone_goes_backwards`
  fails on the old logic (selected box 11 instead of 13) and passes on the new one. Whether the real window's cause was exactly this, or the test script's
  `keybd_event` sending no Shift, is **not established** (real key injection needs the desktop; not driven in this pass).
- **Fix:** the direction is Shift of the key event or the window's Shift state; and while the canvas has the keyboard focus it sets egui's focus lock filter
  (Tab and the arrows), so egui's own focus navigation no longer moves the widget focus on the same keypress (test
  `tab_does_not_move_the_widget_focus_away_from_the_focused_canvas`). GUI crate: 201 tests passed.
- **Unverified:** the real window with real Shift+Tab (re-run the schematic rows of `tools/verify-schematic.ps1` with Shift sent via `SendInput`).

## 4. OQ-42: hashes of the built packs in the shipped index
- `similera-cli data build` from the author's X-Ray copy and the real chip databases (the 200T one is in WSL `~/chipdb-200t-probe`, SHA-256 `a7b19443...bd254e`
  = the recorded value [M]; the 50T one is the bundle's, `ee4ff400...59bd59b21`):
  - `artix7-xc7a200t`: 14 files, **6,759,898** bytes, zip `fd0243dc18cd8b34cc36c866fe311f250e22351a87fc16eadccfdd450fe24215`,
    tree `1a5bb97c4113c1dd4ccad54ca350737ed149609808f723a6acafe3d1a01f8f33`;
  - `artix7-xc7a50t` (also the Basys 3 part): 11 files, **4,251,541** bytes, zip `a000ea2d13e7a8c776c8dd8516eab0da7ec87e2498125a6ad9bd597677351c65`,
    tree `27e6ffc44734218b8a9f0e4e15e212489c1c5cec41ef88db3c153e26eb0546f3`.
- **Deterministic [M]:** two builds of each gave the same zip hash (the writer uses fixed time stamps and sorted entries; no change was needed).
- **Index:** `packs/datapacks.index.json` now has `zip_bytes`, `zip_sha256`, `tree_sha256` for both; the 200T `parts` list is the three package directories of the
  recipe; the hints say the hashes come from the 2026-12-04 build and that the X-Ray upstream revision is not pinned (**Could not verify**). The zips are not
  committed (they are in the scratchpad).
- **Tests** (`core/tests/datapack_cli.rs`): `the_shipped_index_has_recorded_hashes_for_the_built_packs` (always on: 64-hex hashes, sizes, parts);
  `a_rebuild_of_the_200t_pack_matches_the_shipped_index_and_verifies` (rebuilds the 200T pack, compares size and both hashes with the shipped index, imports it
  through the shipped index and expects `(verified)`): [M] **passes** with the untrimmed bundle + `SIMILERA_CHIPDB_200T`; on the default trimmed bundle it prints
  `skipped: the bundle has no xc7a200t data (trimmed bundle)` (the phrase the scheduled regression allows).
- **Unit test updated:** `datapack::tests::builtin_index_parses` asserted that *no* hash was recorded (the old placeholder state); it now asserts that every
  shipped entry has both hashes and a size over 1 MB and no `to be recorded` text. (The first workspace run after the index change failed on exactly this
  one test; everything else was green; fixed and re-run.)
- **Recipe note:** `packs/BUILDING-DATA.md` has a section with the table and how to re-record.
- **Caveat:** the recorded hashes are of *these* inputs; a pack built from another X-Ray checkout has other hashes and imports as unverified.

## Final run [M]
`cargo test --release --workspace --no-fail-fast` with `SIMILERA_BUNDLE` = the default rc.2b bundle (no 50T chip database), own build folder:
**28 suites, 585 passed, 0 failed, 0 ignored** (core lib 238, GUI 201 + 32 (viewer/schem tests), the integration suites incl. `cli_pipe` 2, `datapack_cli` 15).
The tool-backed tests really ran (bundle set); the 200T rebuild test skips here with the allowed phrase (trimmed bundle). Log:
`C:\Research\similera-p1-target-fix\ws-test2.log`. With the untrimmed bundle and `SIMILERA_CHIPDB_200T` set, the two index tests passed (6.2 s).

## Dropped / not done
- (5) the `runs_keep` GUI field: skipped as instructed (OQ-44, later).
- The clipboard test and clipboard code: not touched (author's instruction).
- Real-window checks of items 2 and 3: not done (no desktop input in this pass).
- The `tests` that need `SIMILERA_CHIPDB_200T` skip in the scheduled regression (its bundle is trimmed): allowed skip, same phrase as before.
