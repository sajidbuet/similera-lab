# GUI audit (scripted, real input)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

`gui-audit.ps1` (with `gui-audit-lib.ps1`) starts its **own instance** of `similera.exe` with a private settings folder (`SIMILERA_CONFIG_DIR`), a private copy of the MINI-CPU project and the window title suffix "(audit)", then walks the title bar, menus, toolbar, ribbon, Settings, dialogs, docks, shortcuts and context menus with **real mouse and keyboard input**. Positions come from UI Automation (the `accesskit` feature of the GUI makes every widget visible to it). It writes a table of *area / item / expected / observed / status* (`OK`, `broken`, `not verified`).

**Status of this tool (2026-12-04):** the harness and its single-command mode exist; **no complete run has ever finished** (the full run was paused on 2026-12-03). The partial results are in `similera/tools/AUDIT-RESUME.md` and `similera/gui/GUI-AUDIT.md`. The audit is to be run **just before the release build** (decision DEC-35).

## Prerequisites
- An **unlocked interactive Windows desktop**. The script moves the real pointer and sends real key presses; **do not touch the mouse or keyboard while it runs** (about 10 minutes for all sections).
- A release build of the GUI and a tool bundle: `similera.exe` (the one inside the bundle folder is the one that ships) and the bundle folder (`SIMILERA_BUNDLE` or `-Bundle`).
- No other SIMILERA window needs to be closed, but windows of other programs may cover the audit window and steal clicks: close what you can.
- The keyboard: when the harness cannot give the window the keyboard focus (it lives in a terminal) it falls back to the app's **injection hook** (`SIMILERA_INJECT`); such rows say `hook` in their observed text. They prove the app's handling of the key, not the operating system's delivery.

## One command
```
powershell -NoProfile -ExecutionPolicy Bypass -File similera\tools\gui-audit.ps1 `
  -Exe <bundle>\similera.exe -Bundle <bundle> -Out audit.md -Work $env:TEMP\similera-audit
```
Exit code **0**: no row is `broken` (rows `not verified` are listed, not failures). **1**: at least one `broken` row (or a golden image differs). **2**: the harness itself failed (window not found, exception).

| Option | Meaning |
|---|---|
| `-Sections menus,docks` | run only these sections (default: `titlebar, menus, toolbar, ribbon, settings, dialogs, docks, shortcuts, context`) |
| `-Theme dark` / `-Scale 1.0` | fixed settings for comparable runs (any of the 11 theme ids; the UI scale setting); the Windows display scale is **not** changed by the script and is recorded in the report |
| `-SelfTest` | dry run: parses both scripts, checks the exe, bundle and project, lists sections and golden states; **starts nothing** (exit 0, or 2 with the reasons) |
| `-Golden` | after the sections, capture three fixed states (`main`, `settings`, `about`) and compare them with `similera\tests\golden\golden-<theme>-<state>.png` |
| `-Approve` | same captures, stored as the approved golden images: **look at them first** (`<Work>\shots`) |
| `-GoldenThreshold 0.5` | percent of sampled pixels that may differ (every third pixel in both directions, per-channel tolerance 24); a golden image of another size counts as 100 % different |

**Golden images** are only comparable on the same Windows display scale and monitor resolution; they are not committed by the script. The first `-Approve` on the release PC defines the baseline; an image taken on another PC will differ. Clocks and timestamps in the Messages panel can cause small differences: keep the threshold above the noise you see in two runs of the same build.

## Reading the result and triage
1. Open the table; `broken` rows first. The *observed* column says what the harness saw (names that appeared or disappeared in the UI tree, window rectangles, settings keys read back).
2. A row that is broken because **another window covered the audit window**, a **native file dialog** blocked the GUI (the harness closes those after each step, `Close-Extra`) or the PC was used during the run: re-run only that section (`-Sections`).
3. A real defect: fix it, add a headless test where possible (`gui/src/*` tests drive an egui context frame by frame), re-run the section, then merge the verified rows into `similera/gui/GUI-AUDIT.md`.
4. Captures (`<Work>\shots\*.png`) are screenshots of the app window only (`PrintWindow`); they can contain the project's file names: do not publish them without looking.

## Cost: no model needed
The script is plain PowerShell. Running it, reading the table and filing the failures needs no AI at all; use a model only to fix the failing items. Run it yourself in a terminal.

## Not covered
The flow regression through the GUI (Run Simulation, Synthesis, Implementation, Generate Bitstream, Reports, Pin Assignment round trip, waveform simulate and export, Program Device with one SRAM load and the LED check by a person) is a separate checklist in `README-develop.md` (section "The GUI test"); it is **not** automated by this script yet.

## 2026-12-04 name drift (see gui/SCRIPT-SETUP-FIX-NOTES.md)
The hamburger button is named 'Main menu' and flow items / big buttons are named by their label, not their tooltip: the lib's Expand-NamePattern and Type-Match handle both; regenerate the label/tip pairs from gui/src/main.rs when labels change. Start-App keeps the first-run window off unless SIMILERA_ALLOW_FIRST_RUN is set.

