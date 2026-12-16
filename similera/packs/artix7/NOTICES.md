# Notices of the `artix7` device pack

Copyright (c) 2026 Sajid Muhaimin Choudhury (the pack files: `pack.json`, `synth.ys.tpl`, `netlist.ys.tpl`).

This pack names, and at run time uses, data and tools that carry their own licences. The licence fields below come from
`docs/research/measurements/gui-specs/r6-provenance.md` (2026-12-03) and are a **licence-field list, not a legal review**.

| Component | Licence field | Note |
|---|---|---|
| Project X-Ray database `artix7` (used through `xray_db`) | CC0-1.0 | upstream openXC7/prjxray-db; data files and revision were not compared with upstream |
| nextpnr (Xilinx himbaechel generator and tool) | ISC | the chip databases in `chipdb/` are its output |
| chip databases `chipdb-xc7a100t.bin`, `chipdb-xc7a50t.bin` | follows the inputs [I] | **not committed**; produced by `tools/regenerate-chipdb.sh`; SHA-256 values are in `pack.json` |
| Yosys (with yosys-slang), fpga-as, openFPGALoader | ISC; Apache-2.0; Apache-2.0 | run as separate programs from the tool bundle |

Programs listed in `pack.json` are not part of this folder; the bundle's own notices apply to them (`THIRD_PARTY.md`).
