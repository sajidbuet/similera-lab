# Scheduled regression (report only)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

A Windows scheduled task runs `scheduled-regression.ps1` in two windows every day. It uses **no Claude tokens**, **edits no code, commits nothing, pushes nothing,
never touches `main`, never programs a board, never changes a driver** and uses no network except one `git fetch origin feature/p1-core` (best effort: if it fails the
local branch is tested and the report says so).

## When it runs
| Window | Time | Task |
|---|---|---|
| Night | 23:00 - 07:00 (next day) | `SimileraRegression-Night` |
| Day | 09:00 - 17:00 | `SimileraRegression-Day` |

The schedule ends on **Monday 2026-12-07 07:00** (trigger `EndBoundary`; the script also exits at once after that moment). Set up on Friday 2026-12-04 the windows are:
Fri 23:00-Sat 07:00, Sat 09:00-17:00, Sat 23:00-Sun 07:00, Sun 09:00-17:00, Sun 23:00-Mon 07:00 (the Friday 09:00-17:00 window was already running when the tasks were created).
A run never starts a step it cannot finish: every step has a timeout capped by the time left in the window, the whole process tree of a step is killed on timeout or at the window end, and a second run refuses to start while `run.lock` belongs to a live run.

## What it does (in order)
1. **sync-checkout**: `git fetch origin feature/p1-core`, then `git checkout --detach --force origin/feature/p1-core` in its own worktree `C:\Research\similera-reg` (falls back to the local branch if origin is unreachable); the commit under test is recorded.
2. **build**: `cargo build --release --workspace --locked --offline` into its own target folder `C:\Research\similera-reg-target` (development sessions are not disturbed).
3. **bundle**: a stable copy of the tool bundle in `C:\Research\regression-bundle`, built once by `similera\tools\make-bundle.ps1 -With50T` (the 50T chip database is included because a repository test expects it, OQ-45; rebuilt only if that script changed or the 50T file is missing; if its inputs are gone it falls back to a copy of the newest scratchpad release bundle). The fresh `similera.exe`, `similera-cli.exe`, packs, board and templates of the commit are copied into it. `SIMILERA_BUNDLE` points there.
4. **cargo test**: `cargo test --workspace --release --locked --offline -- --nocapture`; per-run counts of suites, passed, failed, ignored. **The run fails if a tool-backed test prints "skipped" while the bundle is set** (the symlink skip of a non-elevated session is ignored).
5. **CLI flow checks** on the `led4` and `mini-cpu` fixtures: doctor, packs list, validate-pack (device and board), data verify, explain, simulate (`TB RESULT: PASS (32 checks)`), build (bitstream 3,825,892 bytes), lint, schem, simulate-netlist (0 mismatches), report, pins check.
6. **clean-run**: once per calendar day: `make-bundle.ps1 -Zip` builds a fresh release bundle zip (100T only), it is unpacked into `C:\Research\regression-bundle-unzipped`, and `clean-run.ps1` (empty-environment emulation) runs from it.
7. **GUI part, only if the desktop is available**: the session must be Active and the input desktop must be the unlocked `Default` (not the lock screen), and the user must have been idle for 60 s (waits up to 10 minutes, then skips). It then runs `gui-audit.ps1` (dark theme, scale 1.0, `-Golden` only if `tests\golden\*.png` exist, never `-Approve`) and every `verify-*.ps1` script that exists, each with a hard timeout and at most one retry. Otherwise it logs **`GUI skipped: desktop locked/unavailable`** and finishes.

While the PC is **locked or the Remote Desktop session is disconnected**: steps 1-6 run (they need no desktop); the GUI part is skipped and logged. While it is **unlocked and you are away**: the GUI part runs and moves the real mouse; if you come back during a script you will see it (the idle check only protects the start of each script).
The run keeps the PC awake during the window (`SetThreadExecutionState`) and lets it sleep again afterwards.

## Where the results are
`C:\Research\regression-logs\<yyyy-MM-dd_HHmm>\`: `status.json` (updated after every step), `run.log`, one log per step, `summary.md` (written at the end), `gui-*.md` result tables;
`C:\Research\regression-logs\latest.txt` (path of the latest run folder) and `history.csv` (one line per run).

## Check the progress
```powershell
powershell -File C:\Research\regression-tools\regression-status.ps1             # one screen: active?, window, current step, PASS/FAIL/SKIP, commit, last 15 log lines, next start
powershell -File C:\Research\regression-tools\regression-status.ps1 -Follow     # refresh every 5 s (Ctrl+C stops the display, not the run)
powershell -File C:\Research\regression-tools\regression-status.ps1 -History    # table of the past runs
powershell -File C:\Research\regression-tools\regression-status.ps1 -Tail 40    # more log lines
powershell -File C:\Research\regression-tools\regression-status.ps1 -Open       # open the log folder
Get-Content (Get-Content C:\Research\regression-logs\latest.txt)\run.log -Tail 30 -Wait
Get-Content (Get-Content C:\Research\regression-logs\latest.txt)\summary.md
Get-ScheduledTask -TaskName SimileraRegression* | Get-ScheduledTaskInfo
```

## Stop, disable, remove
```powershell
Stop-ScheduledTask    -TaskName SimileraRegression-Night      # stops a running window (its child processes are killed with it; run.lock is then stale and ignored)
Disable-ScheduledTask -TaskName SimileraRegression-Night      # and -Day: no further starts
powershell -File setup-scheduled-regression.ps1 -Remove       # removes both tasks (scripts, logs and the worktree stay)
```

## Setup
`powershell -File similera\tools\setup-scheduled-regression.ps1` copies the three scheduler scripts to `C:\Research\regression-tools`, creates the worktree `C:\Research\similera-reg` if missing, and registers the two tasks
for the current user with normal privileges ("run only when the user is logged on", start when available, no stop on battery, 8 h limit, do not start a second instance). Nothing needs elevation (a normal-privilege task is enough: the build, the tests and the GUI scripts run in your own session).
Changes to the scripts in the repository reach the task only after setup is run again (the task uses the stable copies).

## Limits and honest notes
- Whether a task really starts at 23:00 while the screen is locked can only be seen when it has run (`Get-ScheduledTaskInfo` shows `LastRunTime` and `LastTaskResult`). "Run only when the user is logged on" needs you to stay signed in (locked is fine, signed out is not; a disconnected Remote Desktop session stays signed in).
- The GUI scripts drive the real desktop (mouse, keys, window captures). A locked screen or a disconnected session cannot run them: they are skipped, never faked. Rows that came out blank are reported as SKIP.
- Git may report "dubious ownership" for worktrees whose `.git` is owned by Administrators: the scripts pass a per-command `-c safe.directory=...` and never change the global git configuration.
- The scheduled run tests what is on `origin/feature/p1-core` at the start of each window; commits pushed during a window are tested in the next one.
- Evidence labels: everything in the reports is [M] measured by that run on this PC; nothing is inferred.

## How long a run takes (benchmark, `docs/research/measurements/regression/benchmark.md`)
[M] = measured here on 2026-12-04 at commit 57a8f71; [E] = estimated from earlier results.
- Cold target folder (first run): build **137.7 s** [M]. Warm: build 1 to 2 s [M].
- `cargo test --workspace` (27 suites, 568 tests): 280.7 s with the cold test compile, **202.3 s warm** [M]; peak working set 1.2 to 1.8 GB [M].
- CLI flow checks: about 27 to 30 s [M] (the two builds are 10 s each). Clean-run on a freshly built zip (bundle zip 26.7 s, unpack 3.3 s, run 18.7 s): 48.7 s, once per day [M].
- **Headless total, steady state: 236 s (3 min 56 s) [M]**; first full run 390 s [M]; everything from a cold folder about 9 min [M parts].
- GUI part (audit + every verify script): **about 35 to 70 min, up to about 2 h with retries [E]**; not measured because the desktop was in use.
- One window: about 4 to 5 min with the desktop locked; about 40 to 75 min with it unlocked and you away. One full cycle uses under 15% of an 8 h window.
- Disk: target folder 976 MiB, bundle 488 MiB, zip folders 440 + 105 + 440 MiB, logs about 35 MiB per run [M].
- Build, tests and flow checks run at BelowNormal priority; the effect on interactive use was not measured.

## Known findings of the first runs
- `pack::tests::chipdb_verified_against_bundle_when_present` fails on the default (100T-only) bundle because the Artix-7 pack lists the 50T chip database (open point OQ-45). The regression bundle is therefore built with `-With50T`; with it 568 tests pass.
- Three skips are expected and ignored by the guard: "the bundle has no xc7a200t data (trimmed bundle)", "this bundle has the 50T data (fifty_t_example_builds_build_only runs instead)" (the regression bundle carries the 50T chip database) and the symlink skip of a non-elevated session. Any other "skipped" line fails the run.


