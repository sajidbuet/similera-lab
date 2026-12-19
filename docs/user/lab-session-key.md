# Session key for submission codes (instructors and TAs)

Copyright (c) 2026 Sajid Muhaimin Choudhury.
Licensed under the Apache License, Version 2.0.

SIMILERA 1.0.0-beta.1 and later. Author's decision of 2026-12-16 ("option 1: TA session key").

## Why

The Lab panel shows a **submission code** that the TA records at the board demo; `lab verify` later recomputes it from the submitted zip,
so a design changed after the demo shows as `code_mismatch`. SIMILERA's source is public, so a code made only from the project files
(the **unkeyed** code) can be computed by anyone who has the files. With a **session key** the code is an HMAC-SHA-256 keyed with a
random key that only the instructor and the TAs know, so a student cannot make a matching code for another design without the key.

The code looks the same either way (`XXXXX-XXXXX-XXXXX-XXXXX-C`, with a check character), so sign-off forms and QR codes do not change.

## What SIMILERA never does with the key

- It is not in the source, the lab file, the installer or the settings.
- SIMILERA does not write it to any file: not SUBMISSION.txt, not the zip, not run records, not logs. SUBMISSION.txt has only the
  **key id** (`key_id: 7Q2M ...`), 4 characters derived from the key, so the TA knows which key to verify with. The key id does not
  allow recovering a key made by `lab key new`.
- The Lab panel never shows the key: only "set, key id 7Q2M".

## Instructor: before the session (Full edition)

The Lab edition has no command line. Use the Full edition's `similera-cli`:

```
similera-cli lab key new --label "Lab 3 Sec A2 2026-12-16"
```

It prints the key (16 characters, 80 bits from the operating system's random number generator), its key id and a line for a keys file.
Make one key per lab session. Keep a **keys file** (a text file, not in any shared or student-readable folder):

```
# lab 3, December 2026
7K3M-Q9TV-2XHD-8RWN   Lab 3 Sec A2 2026-12-16
ZP4C-1H8W-6TQR-B0XE   Lab 3 Sec B1 2026-12-17
```

One key per line, optionally followed by spaces and a label; lines starting with `#` are comments. Give each TA only the key of their
session, not by a channel students can read (not a Teams post).

## TA: at the start of the session, on each lab PC

1. Open SIMILERA (Lab or Full edition) and a project, so the Lab panel shows.
2. Type the key into **Session key (TA)** (the field is masked) and click **Set**. Case, spaces and `-` do not matter; O is read as 0,
   I and L as 1. A key shorter than 10 characters is refused (LAB-020).
3. The panel shows "set, key id ....". The code is now labelled **Submission code**; without a key it is labelled
   **Submission code (unkeyed)**.

The key stays in memory until SIMILERA is closed (or **Clear key**). It is kept when the student changes project and after
**Finish and clear**, so it is entered once per PC per session. If SIMILERA is closed and opened again, type it again.

## TA: checking submissions

Command line (Full edition):

```
similera-cli lab verify <folder of zips> --published lab3.simlab --signoff responses.xlsx --keys lab3.keys --out results.csv
similera-cli lab code <unzipped project> --student 2006001 --key 7K3M-Q9TV-2XHD-8RWN
```

In the window: **Check Submissions**, row **Session keys (optional)**: **Load keys file...** or paste one key (and a label) and **Add**.
The keys are kept in memory only; **Clear keys** forgets them. The results have a **Key** column (also the last CSV column, `key`).

| Recorded code | Result |
|---|---|
| matches the keyed code of one of the keys | ok; the key's label and key id are shown |
| matches only the unkeyed code (keys were given) | accepted with the flag `unkeyed` (the PC had no key set) |
| matches the other edition's code (keyed or unkeyed) | `edition_mismatch(recorded_...)`, and `full_edition` where the lab asks for the Lab edition |
| matches nothing | `code_mismatch` |

SUBMISSION.txt naming a key id that none of the given keys has adds `key_not_loaded(<id>)`: load the right session's key. Without
`--keys`, a check reads as before (no `unkeyed` flag), but keyed codes cannot be checked.

Passing a key with `--key` on the command line may leave it in the shell's history; prefer `--keys <file>` for `lab verify`.

## Limits

- The key protects the code only while students do not have it: a key typed on a student's PC is in that PC's memory while SIMILERA runs.
- A keyed code still proves only that the design matches the one the TA saw; marks come from the TA's own re-run.
- A typed key with little randomness (a word, a date) can be guessed from a recorded code; use keys from `lab key new`.
- **Option 3 (TA-side sealing)**, where the code is sealed on the TA's own device, is planned for a later version.
