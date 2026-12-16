# Script setup fix, 2026-12-04 (evening) - GUI test scripts only, no product code

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Evidence: the forced regression run `2026-12-04_2104` (`C:\Research\regression-logs\2026-12-04_2104\`): the audit had 55 broken rows of 125 and
`verify-gs1-gs12` failed 9 of 23 rows. Labels: [M] measured here, [I] inferred.

## Hypotheses and what the evidence says
| Hypothesis | Verdict | Evidence |
|---|---|---|
| (a) the first-run Check Environment window covers the UI on a fresh settings folder | **refuted as the cause** (kept as a safeguard) | `gui-audit.ps1` line 67 already wrote `first_run_done=1`; in `verify-gs1-gs12` the first-start rows PASS (window shows, `first_run_done=1` saved, second start shows no window); 7 of the other scripts already set `SIMILERA_NO_FIRST_RUN`. Safeguard added anyway: `Start-App` now sets `SIMILERA_NO_FIRST_RUN=1` unless the script sets `SIMILERA_ALLOW_FIRST_RUN` (only `verify-gs1-gs12` does) |
| (b) the Menu button lookup drifted | **confirmed** | the audit looks for the name `^Menu$`; the app now names the hamburger button **"Main menu"** (`main.rs:2192`, `a11y::name(&hresp, "Main menu", true)`; the tooltip stays "Menu"). The first broken row is `title bar | Menu button -> new:`; the 25 `menu` rows, most `dialog` rows and the `dock | reopen ... via Window >` rows open a menu first, so they cascade from it. [M] after the fix: the button is found as `Main menu` (type Button), the menu opens (File entry) and closes again |
| (b2) same drift for flow items and big buttons | **confirmed** | scripts found "Run Synthesis", "Check Environment", "Settings" by their TOOLTIP text (e.g. `Synthesize the design for the project`, `Check the tools, the chip databases`, `Project and tool settings`); since the accessible-name pass (`a11y::name`, commit 3725117 and the GS-6v pass) their accessible name is the LABEL (`main.rs` `flow_item`/`big_button`: `a11y::name(&resp, label, true)`) and their UIA type is Button/RadioButton, not Custom. This explains `verify-gs1-gs12` rows 8-9 (Welcome card), 10-16 (Settings > Flow, Build Log chip rows follow from the Settings click) |
| (c) Settings category indices changed | **refuted** | `CATS` in `main.rs:1901`: General 0, Appearance 1, Editor 2, Waveform 3, Tools and paths 4, Flow 5, Advanced 6, Device packs 7, Device data 8; the scripts use 5 (gs11-gs7), 7 (gs13), 2 (gs16), 8 (gs17): all correct |

## What changed (scripts only)
- `gui-audit-lib.ps1`: `Expand-NamePattern` (a pattern that is a substring of a flow item / big button TOOLTIP also matches its LABEL; `^Menu$` also matches `Main menu`; the 17 label/tip pairs are generated from `gui/src/main.rs`), `Type-Match` (Custom, Button and RadioButton are one family), both used by `Find-El`; `Start-App` keeps the first-run window off by default.
- every `verify-*.ps1` that defines its own `Find-ElC` (10 files): the same two helpers; `verify-gs1-gs12.ps1` sets `SIMILERA_ALLOW_FIRST_RUN=1` (it tests the first-run window itself).
- If the app's labels change again, regenerate the pairs (the list in `Expand-NamePattern`'s table) from `flow_item(` and `big_button(` calls in `gui/src/main.rs`.

## Checked on the desktop (author idle 75 s; app launched with a settings file WITHOUT first_run_done) [M]
- no first-run window; 103 UIA elements; `Find-El '^Menu$'` found `Main menu` (Button); click opens the menu (`File` found), a second click closes it. `gui-audit.ps1 -SelfTest -Bundle ...` is ok (exit 0).
- NOT run: the full audit and the verify scripts (the 23:00 window runs them).

## Rows that look like real findings (not explained by the drift) [I]
- `context | editor text / closes by click outside -> opened: True ... still open afterwards: True` (the editor context menu opened and did not close on a click outside) - candidate app defect or script timing; check in the next run after the menu cascade is gone.
- the other `context` rows say `opened: False`: the script's right-click target may have moved (Messages row, waveform signal name need data on screen); check in the next run.
