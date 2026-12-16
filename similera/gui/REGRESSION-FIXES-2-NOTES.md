# Regression fixes, second pass (branch `feature/regression-fixes`, 2026-12-05)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Scope: test scripts and notes only. **No product code changed.** The clipboard test and its code are untouched (the author said to skip it for now).

## What was fixed (details and evidence: `docs/research/measurements/regression/triage-2026-12-05b.md`)
| Script | Fix |
|---|---|
| `verify-wizard-templates.ps1` | the Generate Bitstream click used the old tooltip text; now the label `^Generate Bitstream$` |
| `verify-wave-style.ps1` | the slider edit clicked at the track start (= the minimum = the default); now at 60 % |
| `verify-gs17.ps1` | `View` judged visibility by the app window rectangle; now by the Settings window rectangle (the Install button was below the Settings window's bottom edge on a big app window) |
| `gui-audit.ps1` | dialogs: wait up to 3 s, window titles also from a large element named like a known dialog (diagnostic row on failure); Settings pages: controls = elements new since Settings opened, 900 ms wait after a category click, checkbox toggles polled up to 3 s, UIA toggle state as a second witness; `layout2.json` and state reads nudge a frame and wait past the 2 s throttle; Key-Step waits 700 ms (F11 1.8 s) after a nudge |
| `scheduled-regression.ps1` | new `-Branch <name>` (default `feature/p1-core`, the scheduled tasks never pass it); the argument is copied before the library is dot-sourced (a script parameter is the variable `$script:Branch`; the library's default had overwritten it: first attempt tested the wrong branch); the checkout used a hard-coded `origin/feature/p1-core`; a test window left over from an earlier run (it holds the bundle's `similera.exe`: "being used by another process") is stopped at the start |

## Not changed, still open
- `verify-schematic`: captures came out blank in one session (environment); not re-analysed.
- audit `ribbon | Settings: Ribbon option | not found`: not analysed.
- The clipboard test (known environment-dependent failure in a locked or disconnected session).

## For the author (not run by this session)
The stable copies of the scheduled scripts in `C:\Research\regression-tools` are **unchanged by this pass**; only `scheduled-regression.ps1` changed here (the `-Branch` parameter and the leftover-process cleanup). To use it in the scheduled windows:
```powershell
# 1. merge (fast-forward if feature/p1-core has not moved)
git -c safe.directory=C:/Research/similera-p1 -C C:\Research\similera-p1 fetch origin
git -c safe.directory=C:/Research/similera-p1 -C C:\Research\similera-p1 merge --ff-only origin/feature/regression-fixes
# 2. sync the stable copy when no run is active (regression-status.ps1 shows it), then verify the hash
$src = 'C:\Research\similera-p1\similera\tools'; $dst = 'C:\Research\regression-tools'
Copy-Item "$src\scheduled-regression.ps1" "$dst\scheduled-regression.ps1" -Force
(Get-FileHash "$src\scheduled-regression.ps1").Hash -eq (Get-FileHash "$dst\scheduled-regression.ps1").Hash
# 3. push feature/p1-core only if you want the next scheduled window to use the GUI script fixes (it runs them from its own checkout of origin/feature/p1-core)
git -c safe.directory=C:/Research/similera-p1 -C C:\Research\similera-p1 push origin feature/p1-core
```
Starting a run by hand from a Windows PowerShell 5.1 child launched by a PowerShell 7 shell needs the module path workaround (`$env:PSModulePath` set to the three Windows PowerShell folders before `Start-Process`): otherwise `Get-FileHash` is not found in the child.
