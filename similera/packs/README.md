# Device packs (GB-D1 pack seed)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

`packs/<id>/pack.json` is a device pack (spec 43, 9.12); the board packs are in `../boards/<id>/board.json` (9.13). Version 1 ships one device
pack, `artix7`, read-only next to the program (DEC-21: no per-user folder); 2.0.0 adds `gowin` (Tang Nano 9K, 20K, 4K and 1K). The chip databases `chipdb/*.bin` are **not committed**
(`tools/regenerate-chipdb.sh`); their sizes and SHA-256 values are in `pack.json`, and `pack::check_device_pack` verifies them when the files are
found in the pack folder or in the bundle's `data/chipdb`, and reports `skipped` when they are not.

Code: `similera/core/src/pack.rs` (types, `load_and_check`, `PackResolver`, `BuiltinArtix7Resolver`, `DiskResolver`). Tests:
`cargo test -p similera-core pack` and `--test pack_resolver` (golden files captured by `core/tests/pack-capture-golden.ps1`).

## Pack format 2 (2.0.0): families that are not Xilinx 7-series
`artix7` stays at `pack_format` 1, unchanged. A pack for another family uses `pack_format` 2; SIMILERA 1.0.x refuses it with PCK-001. The keys below are
refused (PCK-008) in a format 1 pack. Example: `core/tests/fixtures/standin` (a made-up family with test programs; test `standin_family`).

| Key | Meaning | When it is absent |
|---|---|---|
| `flow.<step>.program` | the step's program, as a path inside the tool bundle | the program settings decide by the tool id; an id that is not in the registry needs `program` (PCK-006) |
| `flow.<step>.output` | the file the step writes; `place_route` hands its file to `bitstream` | the redirected `stdout`, or the next step's `stdin` |
| `files` | file names in the build folder: `bit` (the file that is loaded) and names of the pack's own, used as `{name}`; each has an ending and `{top}` | `{top}.bit` |
| `constraints.file` | ending of the pin file (`cst`); only files with it are constraints files of such a project; `{pins}` (the same as `{xdc}`) is its path | `xdc` |
| `parts[].settings` | values for `{settings.<name>}`, for example the family name a tool wants; every part has the same names | - |
| `xray_db` | X-Ray data, checked before each build | the family needs none (never allowed for an `xc7` part) |

The place and route program must write its log to `{build}/pnr.log`; frequency and use of the device are read from nextpnr's lines there. The XDC
checks (TIM messages, the rewritten copy for nextpnr) run only for `.xdc`. A pin file without a clock takes the clock of the project's board
(`board=`, `clock.mhz` in `board.json`), else 100 MHz.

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
