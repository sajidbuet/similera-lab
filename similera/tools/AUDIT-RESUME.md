# GUI audit: resume note (work paused by the author, 2026-12-03)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Status: **WIP**. Nothing here is a finished audit. All numbers below are from partial runs on this PC (Windows, 175% scale, 2560x1440).

## What exists
- `gui-audit-lib.ps1`: real-input helpers (mouse with SetCursorPos + mouse_event after a hover, keys with keybd_event and scan codes, window made topmost without
  stealing activation, UI Automation element inventory with names and rectangles, window rectangle and WS_EX_TOPMOST readers, PrintWindow capture of the app window only).
- `gui-audit.ps1`: sections `titlebar`, `menus`, `toolbar`, `ribbon`, `settings`, `dialogs`, `docks`, `shortcuts`, `context`; writes a Markdown table of
  area / item / expected / observed / status. Run: `.\gui-audit.ps1 -Exe <similera.exe> -Bundle <bundle folder> -Work <scratch> -Out <table.md> [-Sections menus,docks]`.
  It starts its own instance with a private settings folder (`SIMILERA_CONFIG_DIR`), a private copy of the MINI-CPU project and the title suffix "(audit)".
  Needs an unlocked interactive desktop; the PC must not be used while it runs (it moves the real pointer).
- GUI change needed by the harness: `eframe` feature `accesskit` (gui/Cargo.toml, Cargo.lock grew by the accesskit crates), which makes every egui widget visible to
  UI Automation. **THIRD_PARTY.md has not been updated for the accesskit crates (licences not checked).**
- GUI fix found by the audit: Esc did not close floating windows. `esc_top(ctx, title)` in `gui/src/main.rs` is now used by the 11 windows
  (`let mut open = !crate::esc_top(ctx, "<title>")`). It compiled and a release build was made; **it was not tested after the change** (the run that would have tested it was stopped).

## Results so far (partial runs, not a complete audit)
- Title bar: menu open/close, click outside closes the menu, maximize and restore, double-click on the bar, full screen and back (the button is named "Leave full screen (F11)"),
  pin on top on/off (WS_EX_TOPMOST read back, pin_top saved): all OK. The maximized window is 2584x1380 px (12 px invisible border each side).
- Menus: File, Edit, Flow, Tools, Window, Help item inventories recorded; enabled states as expected (Stop disabled when idle). Generic effects recorded for each item.
- Toolbar: 7 buttons; Save and theme switch work; flow buttons enabled (the steps are for the regression, not run here).
- Settings: 7 category pages open; the 3 checkboxes toggle and save; all 11 themes selectable and saved (cfg theme=...). The window stays inside the app window.
- Ribbon: 4 tabs (UI Automation names them by their tooltip "Double-click to collapse the ribbon"), buttons of each tab listed, double-click on a tab collapses
  the ribbon (121.7 -> 35.0 points) when tried alone.
- Dialogs: **Esc did not close any of the five main-window dialogs** (before the `esc_top` fix); the close button closes them; a click outside leaves them open (normal).
- Docks: tab clicks and tab close buttons worked in one run; the chevron fold of the left pane worked (layout2.json collapsed 0 -> 1).
- Harness lessons: native file dialogs opened by "Open VCD"/"Save VCD" block the whole GUI until closed (the harness now closes them after each step: `Close-Extra`);
  a second `Get-Els` call returns a fresh tree, PowerShell variables are case-insensitive (a parameter `$Item` shadowed a loop variable); PowerShell state does not survive between tool calls.

## Not done
- Re-run of all sections after the `esc_top` build and after the native-dialog fix (the full run `run6` was stopped when the author paused work).
- `shortcuts` and `context` sections never completed a clean run (the shortcut rows in the last partial run failed because the GUI was blocked by a native dialog, not because the shortcuts are broken).
- Strip titles of folded panes are named by UI Automation as "<title>: click to open as an overlay, double-click to dock": the dock section matches on that, untested.
- The MINI-CPU flow regression through the GUI (Run Simulation, Synthesis, Implementation, Bitstream, Reports tab, Pin Assignment round trip, Build Log link, waveform simulate and
  export, 11 themes capture, Program Device with ONE SRAM load and the LED check by the author) was **not started**. Run-folder layout to check:
  `<project>/runs/<id>/run.json` (status, steps with rc/secs), `steps/*.cmd`, `NN-tool.log`, `commands.jsonl`.
- `GUI-AUDIT.md` was not extended with the new rows; `tools/README` for the audit was not written.

## How to restart
1. Close other windows you care about; do not touch mouse/keyboard while the script runs.
2. Build: `$env:PATH = "$env:USERPROFILE\scoop\apps\mingw\current\bin;$env:PATH"; $env:CARGO_TARGET_DIR='C:\Research\similera-p1-target-a'; cargo build --release -p similera` in `similera/`.
3. `similera\tools\gui-audit.ps1 -Exe C:\Research\similera-p1-target-a\release\similera.exe -Bundle <scratchpad>\similera-bundle -Work <scratch>\aud\runN -Out <scratch>\aud\runN.md`
   (all sections, about 10 minutes; run it in the background and read the output file at the end). Read the table, fix broken items, rerun the sections that failed.
4. Then write the flow regression (same lib: click the toolbar flow buttons, wait for `job=false` in the state file, read `runs/<id>/run.json`), then merge the verified rows into `gui/GUI-AUDIT.md`.
5. Before committing the final version: update `THIRD_PARTY.md` for the accesskit crates (read their licence fields from `cargo metadata`).
