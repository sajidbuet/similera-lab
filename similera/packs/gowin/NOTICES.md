# Notices of the `gowin` device pack

Copyright (c) 2026 Sajid Muhaimin Choudhury (the pack files: `pack.json`, `synth.ys.tpl`, `netlist.ys.tpl`).

This pack names, and at run time uses, tools and data that carry their own licences. This is a licence-field list, not a legal review.

| Component | Licence field | Note |
|---|---|---|
| nextpnr (himbaechel, Gowin) | ISC | https://github.com/YosysHQ/nextpnr |
| Project Apicula: `gowin_pack` and the chip data | MIT | https://github.com/YosysHQ/apicula , version 0.34 as published on PyPI; the data were found by its authors by examining the maker's tools and files |
| tile maps `similera/core/tiles/GW1N-9C.json`, `GW2A-18C.json`, `GW1NS-4.json` and `GW1NZ-1.json` (Device View and I/O banks) | MIT, Copyright (c) 2019 Pepijn de Vos | taken from the Apicula chip data by `similera/tools/gowin-tiles.py`: the kind of each tile, and the bank and tile of each package pin; built into every SIMILERA program; licence text in the repository's `NOTICES.md`, section 2 |
| chip databases `chipdb-GW1N-9C.bin`, `chipdb-GW2A-18C.bin`, `chipdb-GW1NS-4.bin`, `chipdb-GW1NZ-1.bin` | follows the inputs [I] | **not committed**; made by nextpnr from the Apicula data; sizes and SHA-256 are in `pack.json` |
| Yosys | ISC | run as a separate program from the tool bundle |

The programs are not part of this folder. SIMILERA's own build of them is in the `gowin` folder of the tool bundle (`similera/tools/build-nextpnr-gowin.sh`, `similera/tools/gowin-bundle.py`).
"GW1NR", "GW2AR", "GW1NSR", "GW1NZ" and "Gowin" name the chips and their maker; the pack is not a product of Gowin Semiconductor.
