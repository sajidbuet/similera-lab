# Where the data of `board.json` and `layout.json` come from

Copyright (c) 2026 Sajid Muhaimin Choudhury. `board.json` is written by `boards/tools/make-tang-boards.py` and `layout.json` by `boards/tools/make-tang-layouts.py`; change the scripts, not these two files.
Board: Sipeed Tang Nano 20K, chip GW2AR-LV18QN88C8/I7. Read 2026-12-31. **No board of this type was at hand: everything here is from documents.** Facts only were taken; no drawing, picture or text was copied.

| Data | Source |
|---|---|
| pins, their names, supplies of the banks | Sipeed's schematics https://dl.sipeed.com/fileList/TANG/Nano_20K/2_Schematic/v3921_3922/Tang_Nano_20K_3921_Schematics.pdf and https://dl.sipeed.com/fileList/TANG/Nano_20K/2_Schematic/v3923/Tang_Nano_20K_3923_Schematics.pdf |
| buttons S1 (pin 88) and S2 (pin 87) read 1 while pressed; LEDs on pins 15 to 20 lit by 0 | the same schematics |
| bank of each pin | the chip data of Project Apicula (MIT), compared with the schematic |

## Sources for the drawing

| Data | Source |
|---|---|
| position and size of the parts | Sipeed's part maps https://dl.sipeed.com/fileList/TANG/Nano_20K/3_Bit_number_map/v3920/Tang_Nano_20K_3920_ibom.html and https://dl.sipeed.com/fileList/TANG/Nano_20K/3_Bit_number_map/v3921/Tang_Nano_20K_3921_ibom.html (the front is the same in both; the file in the folder v3923 is the map of 3920) |
| outline 54.04 x 22.55 mm | the same part maps |
| outline of the sockets beyond the board edge, colours of the parts | estimated by eye from the maker's pictures; not measured |

The drawing is made new from the measurements. The maker's name, logo and chip markings are left out, and so is the back of the board.

## Open points

- The part map of revision 3923 was not found, so its part positions could not be verified.
- **The drawing and the pins have not been compared with a real board.** `status.tested_on_board` stays `false` until a design built by SIMILERA has run on the board.
