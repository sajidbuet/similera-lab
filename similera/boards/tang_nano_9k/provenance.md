# Where the data of `board.json` and `layout.json` come from

Copyright (c) 2026 Sajid Muhaimin Choudhury. `board.json` is written by `boards/tools/make-tang-nano-9k.py` and `layout.json` by `boards/tools/make-tang-nano-9k-layout.py`; change the scripts, not these two files.
Board: Sipeed Tang Nano 9K, chip GW1NR-LV9QN88PC6/I5. Read 2026-12-29.

| Data | Source |
|---|---|
| pins, their names, the 1.8 V supply of bank 3 | Sipeed's schematic 3674, https://dl.sipeed.com/fileList/TANG/Nano%209K/2_Schematic/Tang_nano_9K_3674_schematics.pdf (facts only; no drawing or text was copied) |
| bank of each pin | the chip data of Project Apicula 0.34 (MIT) |
| LEDs in pin order 10, 11, 13, 14, 15, 16 and on at low level; clock on pin 52; `btn_s1` on pin 4 | also seen on the author's board by the MAVILERA project, 2026-11-30 |

## Sources for the drawing (phase 5; read 2026-12-30)

| Data | Source |
|---|---|
| outline 70.0 x 26.0 mm, pin pitch 2.54 mm, pin rows 22.8169 mm apart, mounting holes 2.2 mm and 20.8 mm apart | Sipeed's dimensional drawing 3672, https://dl.sipeed.com/fileList/TANG/Nano%209K/4_Dimensional_drawing/Tang_Nano_9K_3672_size.pdf |
| position and size of every part, front and back | Sipeed's part maps: https://dl.sipeed.com/fileList/TANG/Nano%209K/3_Bit_number_map/Tang_nano_9K_3674-ibom.html and https://dl.sipeed.com/fileList/TANG/Nano%209K/3_Bit_number_map/Tang_Nano_9K_3672_ibom.html (same outline; same positions of the LEDs, sockets, FPGA and pin rows in both) |
| colour of the LEDs: orange, LED1 to LED6 and the power LED | the parts list in the same part maps ("Orange LED") |
| outline of the USB and HDMI sockets beyond the board edge, colours of the parts | estimated by eye from the photographs below; not measured |
| look of the parts, front and back | photograph at https://www.cnx-software.com/2022/01/17/tang-nano-9k-fpga-board-can-emulate-picorv32-risc-v-soft-core-with-all-peripherals/ ; front with pin names at https://wiki.sipeed.com/hardware/en/tang/Tang-Nano-9K/Nano-9K.html |

To look at only: the drawing is made new from the measurements. No photograph, drawing, logo or text of these pages goes into SIMILERA.

## What the drawing does not show

- The back of the board, so also the memory card slot there, and the maker's name and logo.
- Pin 47 is drawn on the small display connector; pins 19, 20 and 50 are not on the two pin rows and are hidden.
- **The drawing has not been compared with a real board yet** (the author does this; plan, phase 5).

## Open points

- **S1 and S2.** The schematic names pin 3 "S1" and pin 4 "S2". On the author's board three presses of the button marked S1 were read on pin 4. The file follows the board: `btn_s1` = pin 4, `btn_s2` = pin 3. A press of S2 was not recorded, so pin 3 is the remaining one, not a tested one.
- **LVCMOS18 with pull-up and 8 mA for the LEDs** follows from the 1.8 V supply. Designs built with this file were loaded on 2027-01-02: each of the six LEDs lit alone (seen by camera), on at low level.
- Pins of the flash memory (59 to 62), JTAG (5 to 8), restart (9) and start-up mode (87, 88) are not offered.

`status.tested_on_board` is `true` since 2027-01-02: designs built and loaded by SIMILERA ran on the author's board (one board, one PC): LEDs, serial port at 115200 baud, 26.9994 MHz clock, block memory, multiplier. S1 and S2 were read as not pressed; no press was tried on that day.
