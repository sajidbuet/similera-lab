# Building a data pack (instructor recipe, GS-17)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

A data pack carries the X-Ray data and the chip database of one FPGA fabric, so that another PC can build for that part. Packs are **imported**
(Settings > Device data > Import, or `similera-cli data import`); nothing is downloaded. Spec: `docs/research/43-gui-feature-specs.md` section 5.6.

## What you need
- The X-Ray database folder `prjxray-db/artix7` (the bundle has it under `data/prjxray-db/artix7`), with the fabric directory (`tilegrid.json`,
  `tileconn.json`, `node_wires.json`) and the package directories of the parts you want to offer (`package_pins.csv`, `part.json`, `part.yaml`).
- The chip database of the fabric, `chipdb-<fabric>.bin`, generated with the recipe in
  `docs/research/measurements/gui-specs/chipdb-regeneration.md` (`tools/regenerate-chipdb.sh`). The 200T one took 202 s and 6.1 GiB of RAM in WSL
  [measured]; a student PC does not generate it. Record its SHA-256.

## Build
```
similera-cli data build --db <...>\prjxray-db\artix7 --fabric xc7a200t ^
    --parts xc7a200tfbg484-1,xc7a200tfbg484-2,xc7a200tfbg484-2L ^
    --chipdb chipdb-xc7a200t.bin --id artix7-xc7a200t --title "Artix-7 XC7A200T (build only, untested)" ^
    --out artix7-xc7a200t.zip
```
It writes a plain zip (deflate, no Zip64, no password) whose first entry is `datapack.json` with the SHA-256 and size of every file, and prints:
```
zip_sha256  <64 hex digits>
tree_sha256 <64 hex digits>
```
`--no-compress` stores the files without compression. `--parts` lists the **package directory names** of the database (part names may have an upper-case
letter: `-2L`).

## Check it on a scratch folder (nothing of your install is touched)
```
similera-cli data import artix7-xc7a200t.zip --data-dir <empty folder> --config-dir <empty folder>
```
An unverified pack stops with `DAT-009` and prints the `--trust <12 digits>` to add. Run again with it, then `similera-cli data verify --data-dir <folder>`.

## Make it "verified" for your students
A pack is verified when its SHA-256 (the zip file, or the tree hash for a folder) is in `datapacks.index.json`, the list that ships with the program.
Add the two hashes printed above to the entry with the same `id` (`zip_sha256`, `tree_sha256`, and `zip_bytes`), and ship that index with SIMILERA.
The index has **no URL field**: the program never opens a link taken from it; `hint` is text shown to the user. Without a changed index the pack is
**unverified**: students install it after the "I trust this pack" confirmation, and the decision is written to the trust log.

## The packs recorded in the shipped index (OQ-42, built 2026-12-04)
The build is **deterministic** (fixed time stamps in the zip, entries in sorted order): two builds from the same inputs gave the same zip [measured]. The
index records:

| id | parts | zip bytes | zip SHA-256 | tree SHA-256 |
|---|---|---|---|---|
| `artix7-xc7a200t` | `xc7a200tfbg484-1`, `-2`, `-2L` (fabric `xc7a200t`, 14 files) | 6,759,898 | `fd0243dc...e24215` | `1a5bb97c...f8f33` |
| `artix7-xc7a50t` | `xc7a50tcsg324-1`, `xc7a35tcpg236-1` (fabric `xc7a50t`, 11 files) | 4,251,541 | `a000ea2d...351c65` | `27e6ffc4...0546f3` |

(the full values are in `datapacks.index.json`). Inputs: the author's X-Ray copy (the upstream revision of the database is not pinned: **Could not
verify**) and the chip databases of `docs/research/measurements/gui-specs/chipdb-manifest.txt` (`chipdb-xc7a200t.bin`, 60,818,264 bytes, SHA-256
`a7b19443...bd254e`; `chipdb-xc7a50t.bin`, 30,492,781 bytes, SHA-256 `ee4ff400...59bd59b21`). A pack built from a different X-Ray copy has other hashes and
is imported as **unverified** (the "I trust this pack" confirmation); the zips themselves are not in the repository.
The test `a_rebuild_of_the_200t_pack_matches_the_shipped_index_and_verifies` (`core/tests/datapack_cli.rs`) rebuilds the 200T pack and imports it through the
shipped index; it needs an untrimmed bundle (the 200T X-Ray data) and `SIMILERA_CHIPDB_200T` pointing at the real 200T chip database, and prints `skipped`
otherwise.

## Handing it to students
Copy the zip or the folder to the PC (USB stick, a shared drive, e-mail) and either import it from the Settings page, or copy it into
`<install>\data\packs-import\` and press Refresh: it is listed under "Found in packs-import" and installed only after the confirmation.

## What a pack may contain (everything else is refused with `DAT-012`)
`datapack.json`, optionally `NOTICES.md` and `LICENSE.txt`; `prjxray-db/artix7/<fabric>/{tilegrid,tileconn,node_wires}.json`;
`prjxray-db/artix7/<package>/{package_pins.csv,part.json,part.yaml}` for the packages named in `datapack.json`; `chipdb/chipdb-<fabric>.bin`.
No programs, scripts, shortcuts or libraries, no links, no absolute or `..` paths. Limits: 256 MiB per file, 512 MiB in all, 2,000 files,
compression ratio at most 200 : 1 for files of 64 KiB or more.

## Licence
The X-Ray database is CC0-1.0 (`docs/research/measurements/gui-specs/r6-provenance.md`); the chip database is derived from it by an ISC-licensed tool
(an inference, not legal advice). Put the notices you want shipped into `NOTICES.md` inside the pack.
