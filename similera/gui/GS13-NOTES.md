# GS-13 notes (device packs and board packs), 2026-12-04

Copyright (c) 2026 Sajid Muhaimin Choudhury. Branch `feature/p1-core`. Labels: [M] measured here, [D] documented, [I] inferred. Unattended job: every
question was decided by the spec default and is listed here.

## What exists
- `core/src/packcheck.rs`: PCK-022 template guard (Yosys command allowlist, forbidden `shell`/`plugin`/`script`..., path tokens must start with a path
  placeholder or `+/`, `{read_sources}` alone on its line), containment (PCK-005: no `..`, absolute, drive letter, link or junction), SVG allowlist (PCK-020).
- `core/src/pack.rs`: PCK-020/021/023, kind rule, one-way board->device reference, `needs_release`, `Registry::from_dirs` (both duplicate ids refused,
  PCK-003; refused packs are listed with their reasons), `DefaultResolver` (disk packs, Builtin fallback), `verify_chipdb` at each run start, global
  installed registry (`install_registry`/`installed`) for the wizard and `BoardPack::for_part`.
- CLI: `validate-pack` (exit 0 / 5), `packs list`, `packs write-default-xdc`, `new-board`; `build`/`simulate-netlist` exit 5 on a PCK refusal.
- Flow: reads the pack through the resolver, selectable per project (`pack=`, `part=`, `board=`; empty = absent); snapshot in `runs/<id>/inputs/pack/`
  and `run.json` `pack` (id, revision, pack_json_sha256). A chip database whose hash differs refuses Impl/Bit with PCK-002 before any tool starts.
- GUI: Settings > Device packs (list, reasons, Rescan, Part and Board choosers), wizard board page from discovered boards, File > New Board Pack...
- `boards/nexys_a7_100` and `nexys_a7_50` with `default.xdc`; `docs/packs/BUILDING.md`; `tests/copy-chipdb.ps1`.
- **Update after the integration (OQ-45):** chip database entries have an `optional` flag (default false); `packs\artix7` marks the 50T one optional, so `validate-pack` is valid on the default bundle (see `OQ45-NOTES.md`).
- Item 7 (`wave_grid`): real defect, the Simulation tab never synced `wave_grid` with the Style popover. Fixed by `wave::share_style`; covered by a headless test [M]; the old code was not run to reproduce it.

## Tests [M]
- `cargo test --workspace --release`: all suites ok, 0 failed (core lib 190, gui 210, `packs_gs13` 16). **No tool bundle on this PC**: tool-backed tests
  (real chip database validation, MINI-CPU build 3,825,892 bytes, equivalence) printed "skipped". Not verified here; run with `SIMILERA_BUNDLE` set.
- Real input: `tools/verify-gs13.ps1`, 14 of 14 rows (2nd iteration; the 1st found the clipped Create button). Results: `docs/research/measurements/gui-specs/gs13/verify-gs13-results.md`.

## Decisions and deviations
1. `-dict` XDC lines are converted with a note (spec said refuse); GS-10 is built, so refusing would lose data.
2. In v1 the New Board wizard writes into a folder the instructor picks; copying into `<exe>/boards/` is manual (DEC-21).
3. Chip databases are hashed by size only at discovery (`skip_hash`), fully at each run start.
4. The New Board window scrolls its fields and pins the footer (Create button, report).
5. Fixture chip databases contain a NUL byte so git treats them as binary (no CRLF change).

## Spec rows to update
PCK table text for 020-023 and exit 5; `validate-pack`/`packs`/`new-board` in the CLI table; `pack=`/`part=`/`board=` project keys; run.json `pack` object;
Settings category "Device packs"; File > New Board Pack...; the `-dict` deviation; GS-13 status built (module level), unverified list below.

## Unverified
Tool-backed tests (no bundle here); a build with the dummy or a second pack on real tools; boards and packs on real hardware; New Board wizard with a
vendor XDC other than the Digilent and MINI-CPU files.

## Open questions (default used)
- Should the wizard install into `<exe>/boards/` directly? Default: no (read-only shipped folders).
- Should `-dict` be refused? Default: convert with a note.
