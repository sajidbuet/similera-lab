# Device packs (GB-D1 pack seed)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

`packs/<id>/pack.json` is a device pack (spec 43, 9.12); the board packs are in `../boards/<id>/board.json` (9.13). Version 1 ships one device
pack, `artix7`, read-only next to the program (DEC-21: no per-user folder). The chip databases `chipdb/*.bin` are **not committed**
(`tools/regenerate-chipdb.sh`); their sizes and SHA-256 values are in `pack.json`, and `pack::check_device_pack` verifies them when the files are
found in the pack folder or in the bundle's `data/chipdb`, and reports `skipped` when they are not.

Code: `similera/core/src/pack.rs` (types, `load_and_check`, `PackResolver`, `BuiltinArtix7Resolver`, `DiskResolver`). Tests:
`cargo test -p similera-core pack` and `--test pack_resolver` (golden files captured by `core/tests/pack-capture-golden.ps1`).

## Where this pack differs from the example in spec 9.12 (so that today's flow is reproduced exactly)
| Spec 9.12 | `pack.json` | Why |
|---|---|---|
| synth args `{verbosity_args}`, `{run}/synth.ys` | `-l {build}/yosys.log`, `{build}/synth.ys` | `flow.rs` passes these today; the spec text is GS-13's target |
| place_route without `-l` | adds `-l {build}/pnr.log` | same |
| `{report}` = `{build}/<top>.report.json` | `<top>_report.json` | the name `flow.rs` uses |
| `{placed}` | `<top>_placed.json` | N-05: the routed netlist of `nextpnr --write` (every cell with its bel), read by the Device view. The artix7 pack does not pass it yet (the recorded command lines stay as they are until a new bundle); the Device view then runs nextpnr once more with `--write` |
| `synth.ys.tpl` ends with `write_json {json}` | adds `tee -q -o {stat} stat` before it | `flow.rs` writes stat.txt this way; new placeholder `{stat}` |
| `{chipdb}` = the file inside the pack | pack folder first, else `<bundle>/data/chipdb/<name>` | the bundle keeps the files there today |
| paths in a `.ys.tpl` | forward slashes, quoted if they contain a space | the rule of `qp()` in `flow.rs` |
