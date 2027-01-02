# SIMILERA Lab

Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

SIMILERA (SIMulation and Implementation Lab for Education on Reconfigurable Arrays) is a native Windows application, written in Rust, for teaching FPGA design with Verilog and SystemVerilog on Digilent Nexys A7 boards (xc7a100t). It covers the whole lab: project, sources, simulation with waveforms, pin assignment, synthesis, implementation, bitstream, loading the board, and reports. Step names, panel roles and the `.xdc` workflow follow the conventions of the common vendor tools, so that the skills transfer; SIMILERA is not affiliated with any FPGA or EDA vendor. The back end runs open-source tools (Yosys, nextpnr, Icarus Verilog and others) as separate programs, natively on Windows.

This repository holds the **source code** of SIMILERA and the **releases of the Lab edition**, the edition installed on students' PCs (no command-line program, no test hooks).

## Status

**This branch (`alpha-2.0`) holds 2.0.0-alpha.4, an early version.** SIMILERA Lab 1.0.x (branch `main`) stays the version for the classes of this semester, and students are still encouraged to use it. The alpha installs beside it with its own folder, settings and icon. New in it: the Tang Nano 9K board up to loading, a virtual breadboard, the simulator Celox for live board runs, and a friendlier window; `CHANGELOG.md` has the list and says what was not tested.

The rest of this page is that of 1.0.5.

**1.0.5 fixes faults found with real lab designs:** unsaved edits are no longer lost when another project is opened, SystemVerilog projects work in a folder with a space, designs with common 7-segment port lists simulate, and Simulate Mapped Netlist works with more designs. 1.0.4 fixed three faults: Board Simulation stays maximized when a run starts or stops, the advice for a board that does not answer names the power switch and the power jumper, and undo no longer brings back the text of another project. 1.0.3 fixed faults found while the first lab was recorded: the Four LEDs card, the parameter box of Board Simulation, copy and paste with other programs, and the pin list. 1.0.2 fixed New Project, which refused the Four LEDs example after a change of the project type. 1.0.1 fixed a window fault of 1.0.0: windows opened from the taskbar could stay hidden behind SIMILERA. 1.0.0 was the first full release. Its beta (1.0.0-beta.2) went through a trial on one lab PC on 2026-12-23. Read `CHANGELOG.md` for what is in it and what was checked.

## SIMILERA Web

The same window runs in a browser tab at https://sajidlab.org/similera/web/, for editing, simulation and batch board simulation. Building a design and loading a board need SIMILERA Lab.

## Install (Lab edition)

1. Download `SIMILERA-<version>+lab-setup.exe` and its `.sha256` file from [Releases](../../releases).
2. Check the SHA-256: `Get-FileHash .\SIMILERA-<version>+lab-setup.exe -Algorithm SHA256` must print the value in the `.sha256` file.
3. Run the setup program. It installs for the current user, without administrator rights, to `%LOCALAPPDATA%\Programs\similera-lab`. The setup program is not code-signed, so Windows SmartScreen may ask for confirmation.

SIMILERA works without an internet connection: the setup program contains the program and every tool it runs (synthesis, place and route, bitstream, simulation, the board loader), and nothing is downloaded during setup or use. Links to web pages (project page, a lab's sign-off form) open only when you click them.

To program the board, SIMILERA uses FTDI's driver library (`ftd2xx.dll`), which Windows normally installs, from Windows Update, with the board's USB driver. SIMILERA does not include or install drivers (FTDI's licence does not allow it). **On a PC that is never online, install FTDI's D2XX/CDM driver once beforehand** (FTDI's setup program can be copied to the PC and run offline); building and simulating need no driver. See Help > USB driver for the board.

## Source

The tag `v2.0.0-alpha.4` holds the source of this alpha. The `main` branch holds the source of SIMILERA Lab 1.0.5 (tag `v1.0.5`) and of SIMILERA Web, which is built from the same code. The installers of 1.0.1 to 1.0.3 were built from a separate release line with the same fixes; their source is at the tags `v1.0.1` to `v1.0.3`.

- `similera/`: the Rust workspace (`core`: library and command line; `gui`: the application; `loader`: the board loader), device and board packs, templates, tests and build tools.
- `docs/user/`: user guides (waveform figure export, lab session keys).
- SIMILERA Web: `similera/web/` and `similera/webflow/`; built by `similera/tools/build-web.ps1` and `build-webflow.ps1`.
- Build: Rust stable for `x86_64-pc-windows-gnu` with MinGW; `cargo build --release` in `similera/`; the Lab edition is `cargo build --release --features lab`. `cargo test --workspace --release` runs the tests; tests that need the bundled tools print `skipped` unless `SIMILERA_BUNDLE` points at an installed bundle.
- The installer bundle is assembled by `similera/tools/make-bundle.ps1` from third-party tool builds that are not in this repository.

## Licences

SIMILERA's own code is licensed under the Apache License 2.0 (`LICENSE`, `NOTICE`). The release bundle also contains separate third-party programs, libraries and data under their own licences, some of them GPL or LGPL: see `NOTICES.md` (section 5 lists what could not be verified and what is supplied instead), `THIRD_PARTY.md`, `THIRD_PARTY_LICENSES.txt`, `licenses/` (the manifest of the source archives is `licenses/SOURCE-ARCHIVES.txt`) and the source offer in `SOURCE-OFFER.md`. The complete source archives of the GPL and LGPL components are inside the installer (folder `SOURCES\`) and are also attached to each release as a separate zip. Some code comments refer to `docs/research/...` notes of the author's development records that are not part of this repository; only the licence evidence and build recipes below are published. The licence evidence (an audit of every shipped `.exe` and `.dll`, the source provenance reports) is in `docs/research/measurements/licence/`, and the build recipes of our own tool builds are in `docs/research/measurements/v2-toolchain/` and `docs/research/measurements/k2/`; the Icarus Verilog changes and build scripts of SIMILERA Web are in `docs/research/measurements/web-plan/s1-icarus/`.

## Citation

See `CITATION.cff` (GitHub shows it as "Cite this repository").

## Contact

Project page: https://sajidlab.org/similera/ (contact link on the page).
