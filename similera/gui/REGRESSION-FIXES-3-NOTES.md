# Regression fixes, round 3 (2026-12-05, evening)

Branch `feature/regression-fixes`, based on `origin/feature/p1-core` (63e3469). Scripts only (`similera/tools/*.ps1`); no product code, the clipboard test is untouched.
Evidence: forced run `C:\Research\regression-logs\2026-12-05_1732` (desktop available throughout): 11 of 13 GUI scripts passed; audit 44 broken rows; `verify-wave-style` 1 of 10; `verify-schematic` skipped (blank captures).

## What was changed (all [I] about the causes until a valid desktop run shows otherwise)

| Failure | Probable cause | Change |
|---|---|---|
| Audit, Settings rows: `page X` empty, `theme cards 0 of 11`, `category button not found`, `Ribbon option not found` | A floating window without a `Close window` button (Settings has `Close`, the wizard `Cancel`) stayed open after its row, so the next section's baseline snapshot already contained its controls (nothing was 'new') and later dialogs were hidden behind it | `Reset-UI` in `gui-audit.ps1` now closes every known dialog still open (its Close, Cancel or Discard button, else Esc), up to 6 rounds |
| Audit, dialog rows `did not open (waited 3 s); titles seen: ` after the first row | Same leftover window | Same change |
| Audit run from the command line with `-Sections a,b` | `powershell -File` passes ONE string `a,b`, so no section matched | `-Sections` is split on commas |
| `verify-wave-style`: the edge slider edit had no effect | The popover has TWO sliders (Level width, Edge width, both 0.5 to 6 pt; `wave.rs` ~1658-1660); the script took the LAST Slider-like element of the tree and a mouse click | Sliders are recognised by their UIA RangeValue range (0.5, 6), the Edge slider is the second one, the value is set with `RangeValue.SetValue(1.5)`; click at 60 % and the arrow keys remain as fallbacks; the row reports how the value was set |
| `verify-schematic` skipped: blank captures | `PrintWindow` returned a flat bitmap (egui repaints only on input; first capture after a view change in a Remote Desktop session) | `Shot` in `gui-audit-lib.ps1` counts distinct colours on a 20 x 20 grid and retries up to 4 times (restore if minimised, bring to front, mouse nudge inside the window, flag 2 then flag 0). Never `CopyFromScreen` (would capture other windows) |

## What was verified, and what was not

- Parse check of all changed scripts: 0 errors. `gui-audit.ps1 -SelfTest -Exe ... -Bundle ...`: ok, exit 0 [M].
- **No valid desktop run.** A first targeted run (21:00) was invalid: the Windows lock screen appeared at 21:01 (`desktop locked at 21:01` in the rows; `LogonUI` running). A second runner waited for an unlocked desktop and an idle author until 22:05 and never got one, so `verify-wave-style`, `verify-schematic` and the audit sections (ribbon, settings, dialogs, docks) were **not run**. The fixes above are **unverified on the desktop**.
- The 44 broken audit rows of run 1732 (15 dialog, 12 shortcut, 8 settings, 7 dock, 1 menu, 1 ribbon) are not yet classified beyond the Settings/dialog pattern above; the shortcut and dock rows were not analysed this round.

## To run when the desktop is unlocked, the Remote Desktop window open and you are away (about 15 minutes)

```powershell
# from C:\Research\similera-fix (branch feature/regression-fixes)
$t = 'C:\Research\similera-fix\similera\tools'; $exe = 'C:\Research\regression-bundle\similera.exe'; $b = 'C:\Research\regression-bundle'
powershell -NoProfile -ExecutionPolicy Bypass -File "$t\verify-wave-style.ps1" -Exe $exe -Bundle $b -Work C:\Research\regression-logs\r3-ws-work -Out C:\Research\regression-logs\r3-ws-out
powershell -NoProfile -ExecutionPolicy Bypass -File "$t\verify-schematic.ps1" -Exe $exe -Bundle $b -Work C:\Research\regression-logs\r3-sc-work -Out C:\Research\regression-logs\r3-sc-out
powershell -NoProfile -ExecutionPolicy Bypass -File "$t\gui-audit.ps1" -Exe $exe -Bundle $b -Theme dark -Scale 1.0 -Sections ribbon,settings,dialogs,docks -Out C:\Research\regression-logs\r3-audit-out
```
(If started from a PowerShell 7 shell, set `$env:PSModulePath` to the Windows PowerShell paths first, or `Get-FileHash` is not found in the child.)

## Merge and sync commands for the author (not run)

```powershell
# 1. merge: the branch is a fast-forward of feature/p1-core unless p1-core moved
git -c safe.directory=C:/Research/similera-p1 -C C:\Research\similera-p1 fetch origin
git -c safe.directory=C:/Research/similera-p1 -C C:\Research\similera-p1 merge --ff-only origin/feature/regression-fixes
git -c safe.directory=C:/Research/similera-p1 -C C:\Research\similera-p1 push origin feature/p1-core
# 2. the GUI scripts (gui-audit*.ps1, verify-*.ps1) are run by the regression from ITS OWN checkout of origin/feature/p1-core: the push in step 1 is enough for them.
#    scheduled-regression.ps1, regression-lib.ps1 and regression-status.ps1 are NOT changed in this round: no sync of C:\Research\regression-tools is needed.
```
