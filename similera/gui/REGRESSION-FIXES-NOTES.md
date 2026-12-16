# Regression fixes (branch `feature/regression-fixes`, 2026-12-05)

Copyright (c) 2026 Sajid Muhaimin Choudhury. Scripts and notes only; no product code and no clipboard code was changed. Triage with the evidence:
`docs/research/measurements/regression/triage-2026-12-05.md`.

## What was found
- The night run (23:00, commit c43a69f) ran only 2 of 28 `cargo test` suites: the known clipboard failure aborted the rest (no `--no-fail-fast`).
- The desktop locked at about 23:00:50 while the GUI audit ran; 69 rows were recorded `broken` (all consistent with undelivered input) and some `OK` rows were vacuous.
  The 14 `verify-*` scripts were then skipped.
- The editor context-menu row counted the status text `(Ln 9, Col 25)` as an opened menu (false positive).
- No confirmed application defect can be read from these two runs; the first usable audit is an unlocked run on c43a69f or later.

## What changed (scripts under `similera/tools/`)
- `scheduled-regression.ps1`: `cargo test ... --no-fail-fast`; `export::tests::text_reaches_the_windows_clipboard` as the ONLY failed test is `WARN` (known
  environment-dependent), any other failure is `FAIL`; a GUI script that fails after the desktop became unavailable is `SKIP` "GUI incomplete (desktop locked at HH:mm)";
  summary shows WARN and "GUI incomplete".
- `regression-lib.ps1`: WARN counted. `regression-status.ps1`: shows WARN.
- `gui-audit-lib.ps1`, `gui-audit.ps1`: lock-aware rows (`not verified: desktop locked at HH:mm`), no clicking into the lock screen, exit code 3 = INCOMPLETE (not a failure), report banner; context-menu rows ignore status-text names.

## IMPORTANT: when do these fixes take effect?
- The scheduled windows run `C:\Research\regression-tools\scheduled-regression.ps1` (the stable copy) and test `origin/feature/p1-core` in `C:\Research\similera-reg`.
- So the three regression scripts take effect only after you **sync the stable copies**; the GUI scripts (`gui-audit*.ps1`) take effect only after this branch is **merged into
  `feature/p1-core` and pushed** (the regression runs them from its own checkout). Nothing was merged or synced by the unattended session.

Commands for you (not run):

```powershell
# 1. merge the branch (the branch starts at origin/feature/p1-core c43a69f, so this is a fast-forward unless p1-core moved)
cd C:\Research\similera-p1
git -c safe.directory=C:/Research/similera-p1 merge feature/regression-fixes
git -c safe.directory=C:/Research/similera-p1 push origin feature/p1-core
# 2. sync the stable copies of the scheduled scripts and verify the hashes
$src = 'C:\Research\similera-p1\similera\tools'; $dst = 'C:\Research\regression-tools'
foreach ($f in 'scheduled-regression.ps1','regression-lib.ps1','regression-status.ps1') { Copy-Item "$src\$f" "$dst\$f" -Force
  '{0}  {1}  {2}' -f $f, (Get-FileHash "$src\$f").Hash.Substring(0,12), (Get-FileHash "$dst\$f").Hash.Substring(0,12) }
```
Do not run the sync while a run is active (`regression-status.ps1` shows it).

## Needs the author with a desktop
- One unlocked, idle audit run on c43a69f or later (Saturday 09:00 window if the PC stays unlocked and untouched, or run `gui-audit.ps1` by hand) to read the real findings.
- The `context` rows for the Sources tree, Messages rows, editor and waveform names should be re-read in that run.
- Staying unlocked during the GUI part: the GUI part waits up to 10 minutes for 60 s of idle time; a locked screen makes it skip (now reported as "GUI incomplete").
