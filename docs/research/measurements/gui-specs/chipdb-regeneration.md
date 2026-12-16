# Chip database regeneration (OQ-13, DEC-13), 2026-12-03, this PC

Copyright (c) 2026 Sajid Muhaimin Choudhury. Labels: [M] measured here (command and output stored), [D] documented (source named), [I] inferred.
Decision (author, 2026-12-03): regenerate both nextpnr chip databases once on this PC with recorded commands, tool versions, input hashes and SHA-256 values before bundling.

## Result
- [M] Both databases were regenerated from the Project X-Ray artix7 database by nextpnr's own Xilinx generator and assembler. **Both outputs are byte-identical to the `.bin` files used so far**
  (same size and same SHA-256):

| Device | `.bba` (generator output) | `.bin` (bbasm output) | SHA-256 of the `.bin` | Same as the existing file? |
|---|---|---|---|---|
| xc7a100t | 168,522,463 bytes, sha256 `4b80d7f3...3111` | 40,105,849 bytes | `5fedc027f346178f24679888fe2efef5c09b2638011c9fdaaa170ffc8895188f` | **yes** |
| xc7a50t | 126,355,706 bytes, sha256 `7f65892c...3728` | 30,492,781 bytes | `ee4ff400cfbeddd1eab0e19914b5cffeeec513bdecb4156f932208659bd59b21` | **yes** |

  Full hashes, tool and file hashes, and timings: `chipdb-manifest.txt` (this folder; the raw output of the script).
- [I] Because two independent runs (the earlier one, made when the databases were first produced for the MAVILERA install, and this one) give the same bytes, the generation is
  deterministic for these inputs, and the existing files were made by this generator from this database. This does not identify the **upstream revision** of the generator or of the database (see below).
- [M] The copies inside the Windows bundle (`similera-bundle/data/chipdb/`) have the same two SHA-256 values.
- Consequence: no re-test of the flow is needed for correctness of the files; the MINI-CPU build (3,825,892-byte bitstream, `similera-cli build`) used the bundle's copies, which are these exact bytes.
  The `.bin` files are still **not committed** (40.1 MB and 30.5 MB); they are produced by the script below.

## Recipe (reproducible)
Script: `tools/regenerate-chipdb.sh` (branch `feature/p1-core`). It runs in WSL (the Nix store holds the two inputs and the native `bbasm` of the earlier cross-build) and needs no network.
```
wsl bash /mnt/c/Research/similera-p1/tools/regenerate-chipdb.sh "$HOME/chipdb-regen"        # devices default: xc7a100t xc7a50t
```
The two steps are exactly the rules of `himbaechel/uarch/xilinx/CMakeLists.txt` (`add_bba_produce_command`) and `cmake/BBAsm.cmake` (`add_bba_compile_command`, mode `binary`, little endian):
1. `python3 himbaechel/uarch/xilinx/gen/xilinx_gen.py --xray <prjxray-db>/artix7 --device <dev> --bba chipdb-<dev>.bba`
2. `bbasm --le chipdb-<dev>.bba chipdb-<dev>.bin`

Inputs (all from the Nix store of the earlier cross-build, `../k2/nextpnr-win/build.nix`):
- [M] nextpnr source `/nix/store/c3bbyy18q8ssy3xa6rljnrk3igkp5zv8-source` (Nix NAR hash `sha256-yCcg1RTgyMgWxCk0v/1bgGpJPv6U2Dr6SplU4xtd8iY=`, from `nix path-info`); generator files `xilinx_gen.py`, `xilinx_device.py`, `filters.py`, `tileconn.py`, `parse_sdf.py` and `constids.inc` with their SHA-256 in the manifest; the shared library `himbaechel_dbgen` tree hash `8415092f...fbf0`.
- [M] Project X-Ray database `/nix/store/lpvnfjnwvagyv9ccyv3xlgjmzxn91k67-source` (Nix NAR hash `sha256-+l8b5kUxQE57M1L73D2jxzfVSbs45mu3AEIhPvIEYZI=`); the `artix7` folder has 774 files and the tree hash (SHA-256 over the sorted list of file SHA-256) `e4cc2e54b22e811a146a781a3615fe9094bcbb6176b12482ab12cfbf807b0f65`.
  [M] The 185 MB `artix7` copy used by the Windows bundle (scratchpad `prjxray-db-artix7`) has **the same 774 files and the same tree hash**: the data files of the bundle are identical to the generator's input.
- [M] `bbasm` `/nix/store/rknkyi71bx0z789s8rlllsh292d2d4kf-nextpnr-bbasm-native-1.0.0/bbasm`, SHA-256 `fb45ba18...6b6e`, built from the same source (`build.nix`).
- [M] Python 3.12.3 (WSL Ubuntu). The CMake rule prefers `pypy3` if found, else `python3`; PyPy was not tried.
- [M] Cost: xc7a100t generator 116.6 s wall, 3.1 GB peak RSS; bbasm 4.6 s. xc7a50t generator 68.5 s, 1.8 GB; bbasm 3.0 s. One core. The whole script about 3.5 minutes on this 16-thread, 16 GB PC (WSL).

## What is still not known (Could not verify)
- The upstream **repository and commit** of the nextpnr source and of the X-Ray database behind these Nix store paths: the paths are Nix "source" copies of local folders; `nix path-info` gives only content hashes (recorded above), no URL or commit.
  The local nextpnr `COPYING` matches upstream's text, and the database README/LICENSE match openXC7/prjxray-db's (`r6-provenance.md`), but a pinned commit is not proved. Pinning needs a fresh clone at a stated commit and a re-run of the script (expected to give the same hashes if the inputs are the same).
- Whether the files would also be bit-identical on another machine or Python version (the generator uses Python hashing/ordering; two runs here with the same interpreter agree). Not tested: another Python, PyPy, native Windows Python.
- Licence of the **output**: [I] follows the inputs (ISC generator, CC0 database; `r6-provenance.md`); not legal advice.

## Status for bundling
- [I] The record the author asked for now exists (commands, versions, input and output hashes). Remaining before a **public** bundle: pin upstream commits (above). For the author's own lab bundle the databases may be used; the manifest travels with the bundle.
