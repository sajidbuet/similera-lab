# Where the data of `board.json` and `layout.json` come from

Copyright (c) 2026 Sajid Muhaimin Choudhury. `board.json` is written by `boards/tools/make-tang-boards.py` and `layout.json` by `boards/tools/make-tang-layouts.py`; change the scripts, not these two files.
Board: Sipeed Tang Nano 4K, chip GW1NSR-LV4CQN48PC6/I5. Read 2026-12-31. **No board of this type was at hand: everything here is from documents.** Facts only were taken; no drawing, picture or text was copied.

| Data | Source |
|---|---|
| pins, their names, supplies of the banks (3.3 V, 2.5 V and 1.8 V) | Sipeed's schematic 3603, https://dl.sipeed.com/fileList/TANG/Nano%204K/HDK/02_Schematic/Tang_Nano_4K_3603_Schematic_.pdf |
| LED on pin 10 lit by 1; buttons S1 (pin 14) and S2 (pin 15) read 0 while pressed | the same schematic |
| bank of each pin | the chip data of Project Apicula (MIT), compared with the schematic |

## Sources for the drawing

| Data | Source |
|---|---|
| position of the parts | measured in Sipeed's placement drawing 3603, https://dl.sipeed.com/fileList/TANG/Nano%204K/HDK/03_Bit%20number%20map/Tang_Nano_4K_3603%28Designator%20Drawing%29.pdf |
| outline 60.0 x 22.86 mm, pin rows | Sipeed's dimensional drawing, https://dl.sipeed.com/fileList/TANG/Nano%204K/HDK/04_Dimensional%20drawing/Tang_Nano_4K_3603%28Dimension%20Drawing%29.dxf |
| outline of the sockets beyond the board edge, colours of the parts | estimated by eye from the maker's pictures; not measured |

The drawing is made new from the measurements. The maker's name, logo and chip markings are left out, and so is the back of the board.

## Open points

- Pins 27 to 35 are supplied with 2.5 V and 13 to 23 with 1.8 V: an LED or a button for 3.3 V does not belong there. The Breadboard tab says so.
- **The drawing and the pins have not been compared with a real board.** `status.tested_on_board` stays `false` until a design built by SIMILERA has run on the board.
