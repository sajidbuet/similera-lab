# Where the data of `board.json` and `layout.json` come from

Copyright (c) 2026 Sajid Muhaimin Choudhury. `board.json` is written by `boards/tools/make-tang-boards.py` and `layout.json` by `boards/tools/make-tang-layouts.py`; change the scripts, not these two files.
Board: Sipeed Tang Nano 1K, chip GW1NZ-LV1QN48C6/I5. Read 2026-12-31. **No board of this type was at hand: everything here is from documents.** Facts only were taken; no drawing, picture or text was copied.

| Data | Source |
|---|---|
| pins, their names, supplies of the banks | Sipeed's schematic 6100, https://dl.sipeed.com/fileList/TANG/Nano%201K/2_Schematic/Tang_Nano_6100-SCH%281%29.pdf |
| RGB LED on pins 9 (red), 11 (green), 10 (blue), lit by 0; buttons A (pin 13) and B (pin 44) read 0 while pressed | the same schematic |
| bank of each pin | the chip data of Project Apicula (MIT), compared with the schematic |

## Sources for the drawing

| Data | Source |
|---|---|
| position of the parts | measured in Sipeed's placement drawing 6100, https://dl.sipeed.com/fileList/TANG/Nano%201K/3_Bit_number_map/Tang_Nano_1K_6100%28Designator%20Drawing%29.pdf |
| outline 58.34 x 21.29 mm, pin rows | Sipeed's dimensional drawing, https://dl.sipeed.com/fileList/TANG/Nano%201K/4_Dimensional_drawing/Tang_Nano_6100.dxf |
| outline of the sockets beyond the board edge, colours of the parts | estimated by eye from the maker's pictures; not measured |

The drawing is made new from the measurements. The maker's name, logo and chip markings are left out, and so is the back of the board.

## Open points

- The chip has no multiplier blocks.
- **The drawing and the pins have not been compared with a real board.** `status.tested_on_board` stays `false` until a design built by SIMILERA has run on the board.
