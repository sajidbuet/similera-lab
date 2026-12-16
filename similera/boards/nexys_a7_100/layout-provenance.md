# Provenance of `layout.json` (Nexys A7-100T board drawing), 2026-12-06

Copyright (c) 2026 Sajid Muhaimin Choudhury.

- **Author and date:** written by SIMILERA (Sajid Muhaimin Choudhury, with Claude Code) on 2026-12-06, report 55 slice A1.
- **Reference used:** one photograph of the author's own board, taken by the author (iPhone 14 Pro; `gui-concept/atrix.jpeg` in the main checkout,
  not copied into the repository). Positions and sizes were read by eye from crops of that photo, rotated 90 degrees; board units = rotated-photo
  pixels minus (490, 200), board 1340 x 1205 units. **Not traced**, no vendor photograph, drawing, SVG or manual figure was opened or used.
- **Generator:** `docs/research/measurements/v2-board/board-art/board_art.py` (Python 3.12.7) writes this file; the copy here is byte-identical to
  the generator's output (generator as committed with this file on `feature/v2-board-sim`, 2026-12-06; first version `fe0f8a0`). Resource ids, LED and switch pin labels come from `board.json` (Digilent `digilent-xdc`, MIT).
- **No trademark text:** no maker, chip-maker, board-name or chip-marking text in any shape; the logo areas of the board are left as plain board.
  Checked by the test `boardlayout::tests::no_trademark_text_in_the_layout`. The program shows the board's name only as plain text ("Nexys A7-100T
  (Digilent)") and says in the About box that it is not affiliated with or endorsed by Digilent (author decision 2026-12-06).
- **Accuracy:** user I/O (switches, LEDs, buttons, display, RGB LEDs, Pmods, connectors) is placed to match the photo; passives, vias, traces and
  small ICs are decorative, placed by eye, not complete or exact. Parts not visible on the front (microSD slot, QSPI flash, accelerometer) are in
  `hidden` shapes, not drawn.
- **Polarity:** the `polarity` values (segments and anodes active low, LEDs and buttons active high, `cpu_resetn` active low) were
  **confirmed by the author on 2026-12-06** (report 55 D3; `polarity_unverified: false`, `polarity_confirmed`). The maker's manual was not read
  (HTTP 403). Lit colours (green LEDs, red segments) remain drawing choices.
- **One shape per resource (report 55 D1, author 2026-12-06):** headers, connectors and chips keep their drawing with no resources; each of their
  resources has a `pin` shape (hover and selection box, not drawn). Pmod pin boxes sit on the drawn holes, numbered from the square pad by the
  Pmod numbering (1-6 in one column, 7-12 in the other; JXADC `xa_p[k]` on pin k, `xa_n[k]` on pin k+6), **inferred, not checked on the
  board**. Other pin boxes only divide the part's area (`note` field), because those pins are not visible on the front. Hidden parts have one
  `hidden` shape per resource. Only a digit (its enable and the shared cathodes) and an RGB LED (three colours) name several resources.
