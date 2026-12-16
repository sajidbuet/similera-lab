# GS-17 notes: additional device data, import and a shipped hash index (branch feature/gs17)

Copyright (c) 2026 Sajid Muhaimin Choudhury. Labels: [M] measured here on 2026-12-04 (this PC, Windows, release build, `SIMILERA_BUNDLE` = the scratchpad bundle), [I] inferred.
Spec: `docs/research/43-gui-feature-specs.md` v12 section 5.6 (DEC-43 to DEC-48). Unattended job: every decision below was taken with the spec's defaults.

## What exists
- `core/src/datapack.rs`: the index (`Index`, `packs/datapacks.index.json`, embedded; no URL field), the manifest (`datapack.json` format 1, kind `xray-fabric`), the
  structural check (closed allowlist, path containment, caps, ratio, byte budget), our own zip reader (stored + deflate by `flate2`, CRC-32 by `flate2::Crc`; no Zip64,
  encryption, multi-disk), `inspect` (check + hash everything), `install` (staging in `<data>/.tmp`, re-verify while writing, rename, record, rollback), `remove`, `cleanup_tmp`,
  `BuildGuard`/`in_use` (DAT-011), `part_gate` (DAT-005), `list`, `verify`, `scan_import_dir`, the trust log, `build::*` (zip writer and pack builder: the instructor recipe and the tests),
  and `cli` (`similera-cli data list|import|remove|verify|build`). `DAT-001..013` rows with explanations (`core/explanations.md`: 13 entries; the GS-2 drift tests pass).
- `gui/src/ui_data.rs`: Settings > Device data (the 8th page): table, Import zip/folder, Verify, Refresh, Found in packs-import, progress with Cancel, the confirmation window, the trust log.
- `similera-cli build` stops with DAT-005 (exit 1, no run folder) when the build goes beyond synthesis and the part's data is not installed; the GUI does the same in `start_run`.
- `packs/BUILDING-DATA.md` (instructor recipe), `tools/verify-gs17.ps1` (real input), `THIRD_PARTY.md` (flate2 as a direct dependency of similera-core; it was already in the lock file).

## Decisions I took (defaults of the spec unless stated)
1. **Same pack twice** = `DAT-010`, exit 0 (Info). **Target exists with other content** (default data or another pack) = `DAT-008`, exit 1, nothing changed (the spec leaves this id open: "a refusal").
2. **Exit codes:** 0 installed or nothing to do (DAT-010); 1 DAT-005/007/008/011 and a bad `remove` id; 2 usage; 3 no data folder; 5 every check (DAT-001 for list is exit 1, see 3).
3. **Bad or newer index:** `data list` prints DAT-001 and exits 1 but still lists; `data import` goes on with an empty index (every pack unverified, so it needs `--trust`) and prints DAT-001.
4. **CRC-32 mismatch in a zip entry = DAT-003** (the content differs from what was declared), a decoder error or truncation = DAT-002, more data than declared = DAT-006.
5. **Ratio cap** (200 : 1) applies to entries of 64 KiB or more only (a small regular file may compress further without being a bomb); entries without compressed bytes are DAT-002.
6. **Allowlist before the "listed" check:** a zip with `evil.exe` and a valid manifest gives DAT-012; with no `datapack.json` it gives DAT-013 first.
7. **Part names may have an upper-case letter** (`xc7a200tfbg484-2L`): found by the real 200T data (the first run of `real_200t_data_*` was refused DAT-013); the directory name is compared exactly.
8. **`--trust`** needs 12 or more hex digits that are a prefix of the pack's SHA-256 (the zip file hash, or the tree hash for a folder). No `--yes`. The CLI logs `verified` and `trusted-by-user`; `declined` is logged by the GUI (Cancel, Esc). A refusal without `--trust` is not a decision, so it is not logged.
9. **Trust log** = `<settings folder>\datapack-trust.jsonl` (`SIMILERA_CONFIG_DIR` or `%APPDATA%\similera\gui-polish`), source = file or folder name only. A record only; every unverified import asks again (OQ-33).
10. **Default set row** = `artix7-xc7a100t`; `verify` checks its chip database against the recorded SHA-256 of the built-in pack; the default X-Ray files have no recorded hashes (counted, not checked).
11. **Remove** deletes only the units listed in the record (each re-checked: `prjxray-db/artix7/...` or `chipdb/...`, containment, not a link now) and the record; `installed/<id>/` keeps `datapack.json` and notices while installed.
12. **Lock:** `BuildGuard::acquire(data, label)` writes `.locks/<label>-<pid>-<n>.lock`; a lock younger than 24 h counts as a build. **Nothing takes it yet**: `flow.rs` belongs to the flow owner (OQ-14), so DAT-011 is real in `remove` but no build holds the lock until the flow owner calls `BuildGuard::acquire` around a run (one line).
13. **`data build`** (instructor recipe) writes a deflated zip whose first entry is `datapack.json`; `--parts` are package directory names.
14. The index entries for the 50T/35T and 200T packs carry `to be recorded` hashes: nothing is verifiable against the shipped index until a pack is built and its hashes are added (the spec says the same).

## `main.rs` hunks (for the merge with feature/p1-core; all small)
1. `mod ui_data;` after `mod clock_card;`.
2. `Shell.data: ui_data::DataPage` (field after `clock`) and `data: Default::default()` in the constructor.
3. `windows()`: first lines after `let p = self.s.p;`: `set_data_dir` once (removes a leftover `.tmp`), then `data.tick(...)`; its notes go to `msgs` and a toast (`messages::Sev` converted to `flow::Sev`).
4. `settings_window`: `CATS` gets a 8th entry "Device data" (appended: the other category numbers do not change) and an arm `7 => { set_data_dir; data.page(ui, ctx, &p) }` before the `_ =>` arm.
5. State dump: `+ " " + &self.data.state_line()` (keys `data_rows`, `data_installed`, `data_busy`, `data_confirm`, `data_found`, `data_trust`).
6. `start_run`: the DAT-005 gate for `Step::Impl | Step::Bit` (before `plan_steps`).
Other files touched: `core/src/{lib,cli,explain}.rs` (one line each; cli.rs also the gate), `core/Cargo.toml`, `Cargo.lock`, `core/explanations.md`, `THIRD_PARTY.md`.

## Tests and numbers [M]
- `cargo test --workspace --release` with the bundle: **25 suites, 537 passed, 0 failed** (core lib 227, GUI 192, plus the integration suites).
- New: 33 unit tests in `datapack.rs`, 6 headless egui tests in `ui_data.rs`, 13 integration tests in `core/tests/datapack_cli.rs` through the real `similera-cli data ...`:
  checks 1 to 11 of 5.6.9 (the kill of check 6 is the unit test `killed_import_leaves_only_tmp_and_a_retry_works`: a hook after N files; the CLI test checks that a leftover `.tmp` is removed at the next start and a retry installs),
  twelve refusals (traversal, absolute, drive, symlink, reparse, exe, dll in chipdb, encrypted, method 9, bomb, over-declared size, not a zip) each with the right DAT id and the data folder byte-identical,
  MINI-CPU on a **default-set-only bundle** (hard-linked, no 50T, no 200T, no gridinfo/harness): **3,825,892 bytes**; after installing a pack: **3,825,892**; after removing it: **3,825,892**;
  DAT-005 for `xc7a200tfbg484-1` without its data: exit 1, no run folder; and the real 200T data of the bundle (32 packages, 43 MiB) packed, imported as verified, verified, removed.
- A realistic pack (the real 200T X-Ray data + a 58 MiB incompressible stand-in for the chip database: 101 files, 101.3 MiB): `data build` 5.1 s (zip 59.7 MiB), `data import` 7.5 s (check + install), `data verify` 0.8 s. The real chip database compresses 11.6 : 1 [M, earlier probe], so the real zip is smaller.
- Real input, `tools/verify-gs17.ps1` (two iterations; the first ran into a layout defect, see below): **15 of 15 rows** (`docs/research/measurements/gui-specs/gs17/verify-gs17-results.md`): page, found list, the confirmation, Enter does not install (it cancels), Esc cancels, install with trust, log, verify, remove.

## Defects found on the way
- The first real-window capture showed the pack table's title column collapsing to one word per line (an `egui::Grid` with wrapping labels). Rows now use fixed column widths (and cards in a narrow page).
- The first real run of the bundle's real data: part names with an upper-case letter (item 7 above).
- `cargo test` of the GUI crate needs MinGW's `dlltool` on PATH (scoop `mingw\current\bin`); `cargo check` does not.
- A first version of the CLI gate stopped `build --to synth` for a bundle without part data and broke `cli_flow::missing_tool_exits_3_without_panic`: the gate now applies only to builds that go beyond synthesis.

## Not verified [I]
- The confirmation window for a **verified** pack in the real window (headless test only: the shipped index has no recorded hash, so the script could only reach the unverified path); the folder picker and the zip picker (native dialogs); Cancel during a long import in the real window; the Settings page in other themes, scales and a 1024x600 window; a pack on a path longer than 240 characters.
- The real 200T chip database (60,818,264 bytes) was not in this run (only a stand-in); the shipped index has no recorded hashes for any pack.
- No GUI or build check on another PC; a Zip with a data descriptor (flag bit 3) is read from the central directory but was not tested with an archive written by 7-Zip or Explorer (only our own writer's archives, which carry the sizes in the local header).
- `BuildGuard` is not taken by any build (decision 12).

## Spec rows to update
5.3: GS-17 built (a: folders, b: zip, trust dialog and log, Settings page, CLI) except the recipe walk-through with the real chip database; 5.6.9: acceptance 1 to 11 as above; 9.4: DAT rows are in `datapack.rs` (`DAT_ROWS`), exit code of DAT-010 is 0, DAT-008 also means "target exists with other content"; 9.7: settings key none new (the trust log is a separate file); module table: `datapack.rs`, `ui_data.rs`, `core/tests/datapack_cli.rs`; THIRD_PARTY: flate2 direct dependency (done here).
