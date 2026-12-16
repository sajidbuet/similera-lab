# Integration notes: GS-17 merge, build lock and part gate, rc.2 bundle (2026-12-04)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Labels: [M] measured in this pass (command and result stated), [I] inferred, [U] not verified. Branch `feature/p1-core`, worktree `C:\Research\similera-p1`. Nothing was pushed to `main`, no tag was made, no board was touched, no driver changed, no network used. The job was unattended (author away until Monday).

## 1. What was done
| # | Item | Result | Commit |
|---|---|---|---|
| 1 | `git merge feature/gs17` | two conflicts, both resolved keeping both sides (see 2) | `4740a76` |
| 2 | `BuildGuard` around each flow run; `DAT-005` part gate on the resolved chip database path | built, 3 new tests | `4740a76` |
| 3 | full `cargo test --workspace --release` with `SIMILERA_BUNDLE` set | 27 suites, 568 passed, 0 failed (see 3) | `87f074a` (test fix) |
| 4 | rc.2 bundle, clean run, doctor, validate-pack, data verify | see 4 | scripts unchanged |
| 5 | version 0.1.0-rc.2, CHANGELOG, README-develop, THIRD_PARTY | done | this commit |
| 6 | relaunch `(p1-core)` | `SIMILERA 0.1.0-rc.2 (p1-core)` running from the unpacked rc2b bundle, pid 25436 [M: title read from the process] | none |

## 2. Merge details and decisions
- **`similera/core/src/cli.rs`:** the two usage strings each added commands; merged into one string (GS-13's `validate-pack`, `packs list`, `new-board` and GS-17's `data ...`).
- **`similera/gui/src/main.rs`, Settings categories:** GS-13 made category 7 "Device packs", GS-17 made category 7 "Device data". Decision: nine categories, 7 = Device packs, 8 = Device data. `tools/verify-gs17.ps1` opened category 7: changed to 8 (`settings_cat=8`). Any other script or note that says "category 7 is Device data" is out of date.
- **`datapack.rs`:** `part_gate` now delegates to `part_gate_with(prjxray, chipdb, part)`, so the flow checks the chip database path it is going to use (the GS-13 resolver may place it in the pack's folder, not the bundle default); `data_dir_of_prjxray` finds `<bundle>\data` from the resolved X-Ray folder for the lock.
- **`flow.rs` (one block at the start of the worker thread):** takes `BuildGuard::acquire(<bundle>\data, "build")` for the whole run (dropped when the thread ends), and for runs that include Implementation or Bitstream checks `part_gate_with` first (a `DAT-005` message and a failed step before any tool starts), else the existing chip-database hash check (`pack::verify_chipdb`). The CLI and the GUI keep their own earlier `part_gate` check (fast refusal before a run folder exists); the flow check is the defence in depth for any other caller.
- **Not changed:** `GS17-NOTES.md` and `GS13-NOTES.md` stay as the sessions wrote them.

## 3. Tests [M: `cargo test --workspace --release --no-fail-fast -- --nocapture`, `SIMILERA_BUNDLE` = the scratchpad bundle, `CARGO_TARGET_DIR` = a separate folder, 200 s]
27 suites, **568 passed, 0 failed**:
`schem_view` 30, `main` (GUI) 196, `lib` (core) 235, `similera-cli` 0, `cli_flow` 2, `clock_field` 3, `datapack_cli` 13, `doctor_cli` 4, `flow_gate` 3 (new), `gs3_delay` 5, `hw_cli` 8, `lint_cli` 8, `messages_fixtures` 5, `mini_cpu` 3, `new_project_cli` 5, `pack_resolver` 4, `packs_gs13` 16, `project_roundtrip` 2, `report_gs8` 2, `report_pins_cli` 5, `rundiff` 7, `runlog_hazard3` 2, `schem_cli` 5, `simnet` 1, `templates_tools` 1, `verbosity_cli` 3 (+ a doc-test target with 0).
- **Did the tool-backed tests run?** Yes: with the bundle set they ran for seconds each (`cli_flow` 9.5 s, `mini_cpu` 10 s, `pack_resolver` 20 s, `packs_gs13` 11 s, `simnet` 14 s, `datapack_cli` 24 s, `verbosity_cli` 23 s). **The GS-13 session's "skipped" came from its shell not having `SIMILERA_BUNDLE`; the bundle exists.** This includes the MINI-CPU build through the pack path (3,825,892 bytes, command lines equal to the golden files: `pack_resolver`, `packs_gs13`).
- **Real skips:** one line `skipped: cannot create a symbolic link here` (`core/src/datapack.rs`, the archive link-entry test of GS-17): this session may not create symbolic links (not elevated). The other 'skipped' strings in the log are test names.
- **Failure found and fixed in my own test:** the first `flow_gate` version loaded the fixture folder itself; the flow creates `<project>\build`, which left an empty `tests/fixtures/led4/build` and broke `cli_flow`'s directory copy (PermissionDenied). The empty folder (created by my test, 15:36) was removed and the tests now use a copy inside the temp bundle layout (`87f074a`).
- **Lock test:** the run of a refused step is over in microseconds, so `lock_is_held_during_the_run_and_released` holds the worker at its first `notify` call until the test has looked at the lock folder.

## 4. rc.2 bundle [M: `similera\tools\make-bundle.ps1 -Out ...\similera-bundle-rc2b -AppDir <release folder> -Zip`, 40 s]
| | rc.1 (earlier report) | rc.2 (this pass) |
|---|---|---|
| files (script) | 1,143 | 1,144 (1,147 after unzipping: 3 files written at zip time) |
| unpacked | 435.0 MiB | 439.6 (script) / 439.7 MiB (after unzip) |
| zip | 103.8 MiB | 105.3 MiB, SHA-256 `6fbf56e8a0f72b9a12090fde21fc594aa375c188d2a9754224129e67ef3c3abf` |
| `similera.exe` / `similera-cli.exe` | | 27.3 MB / 5.0 MB |
| X-Ray data | 80.4 MiB | 80.4 MiB |
- The first rc.2 bundle (`similera-bundle-rc2`, zip `e9feedd7...`) was built before the CHANGELOG was updated, so its CHANGELOG lacked the rc.2 entry; `similera-bundle-rc2b` replaces it (same sizes). Both are in the scratchpad; neither was deleted.
- **Clean-environment run from the unpacked zip** (`tools\clean-run.ps1`, empty environment emulation): **PASS 6 of 6**: programs start; doctor exit 0; MINI-CPU simulation `TB RESULT: PASS (32 checks)`; lint exit 0; build exit 0 with a 3,825,892-byte bitstream in 10 s; 3 run folders. Same account and PC: an emulation of M7, not M7.
- `similera-cli doctor --no-board` on the unpacked bundle: 12 ok, 4 info, 0 warnings, 0 problems, exit 0 (the board was not probed: no board access in this job).
- `similera-cli packs list`: device `artix7` and board `nexys_a7_100`, both state `incomplete` (the pack records `Could not verify` fields; the board has no drawing).
- `similera-cli validate-pack`: board pack **exit 0** (one warning, no drawing). Device pack `packs\artix7`: **exit 5** (`PCK-005`: `chipdb-xc7a50t.bin` is not present) **without** `--allow-missing-chipdb`; **exit 0** with it. Cause: the shipped pack lists the optional 50T whose chip database DEC-49 removed from the default bundle. **Open design point** (not changed unattended): mark optional chip databases in the pack schema, or ship the pack with only the parts whose data ships. **Resolved after this note (OQ-45, author "fix OQ-45"):** the pack schema got `"optional": true` per chip database entry (the 50T one); the absent optional database is `optional, not installed`, exit 0; see CHANGELOG "Fixed" and `similera/gui/OQ45-NOTES.md`. The rc2 bundle folders built before the fix keep the old `packs\artix7\pack.json` until they are rebuilt.
- `similera-cli data verify`: 2 ok (`artix7-xc7a100t` chip database SHA-256 equal to the recorded value; `xray-default` 534 files counted, no recorded hashes for the default X-Ray files).
- Known bundle warnings (also in `bundle-manifest.json`): `LICENSES\GPL-3.0.txt` and `CC0-1.0.txt` missing (release checklist).

## 5. Environment findings
- **Git "dubious ownership":** after the reboot this session was not elevated and `.git` of the worktree is owned by Administrators; git refused every command. Used `git -c safe.directory=C:/Research/similera-p1` per command; the global configuration was **not** changed. The author may prefer `git config --global --add safe.directory C:/Research/similera-p1` once, or running elevated.
- **MinGW on PATH:** a fresh shell needs `%USERPROFILE%\scoop\apps\mingw\current\bin` on PATH for `cargo build` (dlltool); the first build in this pass failed without it.

## 6. Known issues and unverified [U]
- **No real-input (desktop) check was run in this pass** (no audit, no verify script): the merged GUI was built and launched (title and process confirmed) but the Settings > Device packs and > Device data pages, the new category numbering and the flow gate in the real window were covered by the headless tests only. Rerun `verify-gs13.ps1` and `verify-gs17.ps1` (category 8) before release.
- The audit and the flow regression through the GUI, the board load, the lab-PC trial, the GPL-3.0/CC0 texts, the drafts `NOTICES.md` and `SOURCE-OFFER.md`, the settings folder name `gui-polish`: unchanged from rc.1.
- The symlink archive test is not exercised in a non-elevated session.
- `similera.exe` was started from the unpacked bundle folder with the author's real settings (`%APPDATA%\similera\gui-polish`); the window state in `layout2.json` may have been rewritten by the earlier sessions' tests.
