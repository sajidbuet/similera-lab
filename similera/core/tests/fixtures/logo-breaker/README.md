# Logo breaker

Copyright (c) 2026 Sajid Muhaimin Choudhury.

A sample project of SIMILERA for the Digilent Nexys A7-100T (FPGA part `xc7a100tcsg324-1`), written in Verilog.

**Status:** Run on a real Nexys A7-100T on 2026-12-12: the game, the buttons, the tilt paddle and the microphone work (see "Board test"). The other features have not been checked on the board yet.

## What the design does

A brick-breaking game. The wall of bricks is a logo: every 8x8 block of the logo that has a pixel other than the background colour is a
brick. The SIMILERA logo is built into the design (`logo_rom.mem`, held in the FPGA's block RAM from the bitstream), so the game runs on
the board with no card at all. When a microSD card with the two logos is in the slot, the logos on the card replace the built-in one, and
after each completed level the other logo on the card is loaded. Without a card, or with a file that cannot be read, every level uses the
built-in logo.

The game uses every part of the board at once: buttons, switches, LEDs, the 7-segment display, the two RGB LEDs, VGA, the serial line, a
PS/2 keyboard, the accelerometer, the temperature sensor, the FPGA's XADC, the microphone, the audio output, the Pmod ports JA and JD, the
microSD card, the Quad-SPI flash and Ethernet.

The game is drawn at 320x240 game pixels. On the real board each game pixel is 2x2 screen pixels of a 640x480 picture. The game moves once
a frame. A "demo second" is a fixed number of frames (60 on the board, 15 in board simulation); the serial line and the Ethernet report
once a demo second.

## Files

| File | What it is |
|---|---|
| `logo_breaker.v` | Top module: video, game, text, LEDs, 7-segment, serial line, status for the Ethernet |
| `dm_io.v` | Accelerometer (SPI), temperature sensor (I2C), XADC, microphone (PDM), PS/2 receiver, serial transmitter, 7-segment scan |
| `dm_sdfat.v` | microSD card in SPI mode: start-up, MBR, FAT16 root folder, one file read with CMD18 / CMD12 |
| `dm_qspi.v` | Quad-SPI flash in single-line mode through STARTUPE2: read 4 bytes, or erase a sector and program 4 bytes |
| `dm_eth.v` | RMII Ethernet: 50 MHz from an MMCM, PHY reset, link check over SMI, ARP, ping, UDP commands in, UDP status out |
| `dm_dec.v` | Binary to decimal digits for the displays and the serial line, one small shift-and-add-3 converter instead of dividers |
| `dm_video.v` | VGA timing: the board's 640x480 at 60 Hz, or SIMILERA's fast 320x240 simulation mode in Board Simulation (`SIM`), with the pixel in the game's 320x240 layout |
| `logo_rom.mem`, `logo_pal.mem` | The built-in logo (the pixels of the 320x128 wall, one hex digit each) and its 16 colours, read by `$readmemh` |
| `logo_breaker.xdc` | Pin constraints, made by `tools/make_xdc.py` from SIMILERA's board pack for the Nexys A7-100 |
| `tb_logo_breaker.sv` | The testbench for Run Simulation (see "Open and run it in SIMILERA") |
| `similera.proj` | The SIMILERA project file (top module, part, constraints, testbench, simulation time limit) |
| `sdcard/` | The files for the microSD card: `SIMILERA.BMP`, `SAJIDLAB.BMP` |
| `LICENSE-ARTWORK.txt` | The licence of the two logo pictures (see "Artwork" below) |
| `tools/` | `make_bmp.py` (a picture to a 16-colour BMP; needs Pillow), `make_logo_rom.py` (a 16-colour BMP to the built-in logo's two `.mem` files), `make_xdc.py` (ports to constraints) |

Each Verilog file starts with comments that explain the module, its timing and its pins.

## Board controls

### Inputs

| Control | What it does |
|---|---|
| BTNL / BTNR | Move the paddle left / right (4 game pixels a frame) |
| BTNU / BTND | Ball speed up / down (1 to 4) |
| BTNC | Fire a missile (3 for each life and each level; one in the air at a time) |
| CPU RESET | Start a new game when the button is released (the high score is kept; ignored while the card is being read) |
| SW0 | Pause |
| SW1 | Sound on (a beep on each hit) |
| SW2 | The paddle follows the tilt of the board (x axis) |
| SW3 | The paddle follows the XADC input VAUX3 (Pmod JXADC pins 1 and 7, 0 to 1 V). Reads 0 in the board build: see "Board simulation and the real board" |
| SW4 | Microphone on; while on, a loud sound fires a missile |
| SW13 | Ethernet on |
| SW14 | Autopilot: the paddle follows the ball |
| Other switches | Not used |

The paddle follows the first of SW14, SW2 and SW3 that is on; when none is on, the buttons, the A/D keys and the network commands move it.

PS/2 keyboard (scan code set 2): **A** / **D** held move the paddle, **F** fires a missile, **P** toggles the pause.

### Outputs

| Output | What it shows |
|---|---|
| LED15..LED13 | Lives left |
| LED12..LED10 | Missiles left |
| LED9 | Flashes on a hit |
| LED8 | A logo was read from the card |
| LED7..LED0 | Microphone level (a bar, LED0 first) |
| 7-segment, left four digits | Temperature from the ADT7420 sensor in degrees C, with one decimal (dashes when the sensor does not answer; the sign of a temperature below 0 is not shown) |
| 7-segment, right four digits | Score |
| RGB LED 1 (LED16) | The tilt as a colour: x red, y green, z blue |
| RGB LED 2 (LED17) | White on a hit; else green playing, blue paused, red game over, yellow while the card starts up or a logo loads |
| VGA | The game. Top line: score, high score, lives, missiles, level. Bottom line: temperature (T), die temperature from the XADC (D), Ethernet frames received/sent (N), the Pmod JD pins (J), and a status word (the logo's name, `PAUSED`, `GAMEOVER`, `CARD...`, `LOAD nn`, `NO CARD`, `NO FILE` or `BAD BMP`) |
| Audio output | A beep of 2000 Hz (parameter `BEEP_HZ`) on each hit, with SW1 |
| JA1 | Toggles every demo second |
| JA2 / JA3 / JA4 | Playing / paused / a hit |
| JD1..JD4 | Inputs; shown on the screen after `J` |

### Serial line (USB-UART)

115 200 baud, 8 data bits, no parity, 1 stop bit; the board only sends (nothing typed on the PC is read). One line a demo second, for example:

```
LB F00123 X+012 Y-003 Z+064 T+25.0 A2048 D041 S0123 H0456 L3 V01
```

F frame number, X Y Z tilt (64 = 1 g), T temperature in degrees C, A the XADC VAUX3 code (0 to 4095 for 0 to 1 V), D die temperature in
degrees C, S score, H high score, L lives, V level.

### Ethernet (with SW13 on)

- The board is 192.168.1.10 (MAC 02:00:00:00:00:0A). It answers ARP and ping (requests of up to 86 bytes of ping data).
- A UDP packet to port 5006 is a command; its first data byte: `L` or `R` moves the paddle 16 pixels, `F` fires a missile.
- Once a demo second the board sends a UDP packet from port 5005 to 192.168.1.1, port 5005, MAC 02:00:00:00:00:01 (fixed; no ARP
  lookup). Its data is `SIMILERA` and 16 bytes: frame number (2), score in BCD (2), lives (1), level in BCD (1), the ADT7420 register (2),
  x, y, z tilt (3), XADC VAUX3 code (2), XADC die temperature code (2), 0 (1). Whether a real PC with another MAC address receives it:
  Not verified.
- For the real board: connect the board's Ethernet port to a PC whose wired adapter has an address in 192.168.1.x (for example
  192.168.1.1).
- The link is checked only until it is first up. Switching SW13 off stops the Ethernet; it is not reset when SW13 goes on again.

### Quad-SPI flash

The high score is kept at address FF0000h of the flash (A5h 5Ah and four BCD digits). It is read when the design starts and written when a
game ends with a new high score, but only if the parameter `FLASH_WR` is 1 (board simulation). The board build does not write it.

## Open and run it in SIMILERA

SIMILERA writes `build/`, `runs/` and `board-state/` into the project folder, so work on a copy of this folder.

1. **File > Open Project...** (Ctrl+O) and choose the folder. `similera.proj` sets the top module `logo_breaker`, the part
   `xc7a100tcsg324-1` and the constraints `logo_breaker.xdc`.
2. **Board Simulation** (toolbar, or Window > Board Simulation) shows the board. Press **Simulate** to run for the time set in "Run for",
   or **Live** to run until **Stop**. With **Set inputs** on, a click on a switch toggles it and a click on a button presses it.
   - The board simulator defines `SIMILERA_BOARD_SIM`, so `SIM`, `XADC_EXT` and `FLASH_WR` are 1.
   - The `sdcard/` folder becomes the simulated card (a FAT16 image). The flash's contents (the high score) stay in `board-state/` between
     runs.
   - The buttons are read once a frame: a press must last at least one frame (0.9 ms of simulated time).
   - SW14 (autopilot) plays without input. SW13 and SW4 slow the simulation down; leave them off unless you need the Ethernet or the
     microphone.
   - From the command line:
     `similera-cli board-sim <copy of this folder> --run 300ms --engine verilator --run-sim --bundle <bundle> --set sw14=1@0`.
     `--param CLEAR_N=2` ends a level after two bricks and `--param LIVES=1` gives a one-life game.
3. **Run Simulation** (Flow menu, F5) compiles and runs the project's testbench. It does not define `SIMILERA_BOARD_SIM`, so `SIM`,
   `XADC_EXT` and `FLASH_WR` are 0 unless the testbench sets them. `tb_logo_breaker.sv` sets `SIM = 1` and runs 34 ms with no card and the
   autopilot on. It checks the VGA timing, the 7-segment scan, the LEDs, the game start from the built-in logo, the serve, the paddle,
   and the first serial line. It ends with `TB RESULT: PASS (16 checks)` (about 2.7 min on the development PC). The project allows
   600 s (`sim_timeout_s` in `similera.proj`). The VCD holds a few slow pins only. The card, flash and Ethernet are covered by board
   simulation instead.
4. **Run Synthesis** (F6), **Run Implementation** (F7) and **Generate Bitstream** (F8) build the design for the board (`SIM = 0`,
   `XADC_EXT = 0`, `FLASH_WR = 0`). Each step runs the earlier ones first if needed.
5. **Program Device** loads the bitstream into the FPGA's configuration memory (SRAM). It is lost at power-off; SIMILERA does not
   program the flash.

## Preparing the microSD card for the real board

The design reads the card once, when it starts. Insert the card before you program the board.

1. Use an SDHC microSD card. The design addresses the card in blocks; an older standard-capacity card (2 GB or less) is read wrongly.
2. The card needs an MBR partition table whose **first** partition is FAT16 (partition type 04h, 06h or 0Eh). FAT32 and exFAT are not read,
   and neither is a card formatted without a partition table. FAT16 volumes are limited in size (at most 4 GB), and SDHC cards are larger
   than 2 GB, so you may have to create a smaller first partition; Windows calls FAT16 "FAT" in its format dialog. (These limits are general
   facts about FAT16, not taken from this sample.)
3. Copy the files inside `sdcard/` (`SIMILERA.BMP` and `SAJIDLAB.BMP`) to the card's root folder. Do not copy `LICENSE-ARTWORK.txt`; it
   stays with the project. Sub-folders are not searched.
4. Copy the files onto a freshly formatted card: the design does not follow the FAT chain, so a file must lie in one piece on the card.

What happens when something is missing (from the source):

- **No card** (or a card that does not answer): after the start-up tries, the game is played on the built-in logo and the screen shows
  `NO CARD`. A card inserted later is not seen until the board is programmed again.
- **Not FAT16, or a read error**: the built-in logo, `NO CARD`.
- **A file is missing**: the built-in logo, `NO FILE`.
- **A file is not a usable BMP**: the built-in logo, `BAD BMP`.

While the built-in logo is copied into the frame buffer (about 0.4 ms) the screen shows `ROM LOGO`.

Your own logos: 16 colours (4 bits a pixel), uncompressed, BITMAPINFOHEADER (a 40-byte header), at most 320x128 pixels, rows stored
bottom-up (the usual BMP order), colour 0 the background. Keep the names `SIMILERA.BMP` and `SAJIDLAB.BMP`. `tools/make_bmp.py` makes
such a file from a picture (`python make_bmp.py <in.png> <out.bmp> --bg <background RGB in hex>`): it fits the picture inside
(W-12)x(H-12) pixels, centres it, reduces it to 16 colours (median cut), puts the colour closest to the background at index 0 and writes
the rows bottom-up, left pixel in the high nibble. The two BMPs of this sample were made with it from the author's logo files (not included).

To change the built-in logo, make a BMP as above and run `python tools/make_logo_rom.py <your.bmp>` in the sample folder. It checks the
file as the design's card reader does, centres it on the wall and rewrites `logo_rom.mem` and `logo_pal.mem`; build the bitstream again.

## Board simulation and the real board

| | Board Simulation | Real board (board build) |
|---|---|---|
| Video (`SIM`) | `SIM = 1`: SIMILERA's 320x240 simulation mode, a pixel every clock, 90 000 clocks a frame | `SIM = 0`: 640x480 at about 59.5 frames a second (25 MHz pixel clock), each game pixel 2x2 |
| Design clock (`CLK_HZ`) | 100 MHz (the board's CLK100MHZ, as given) | 25 MHz from an MMCM (CLK100MHZ x 10 / 40): one pixel a clock. The serial line, sensor buses, microphone and card clocks are set from `CLK_HZ`, so they run at the same rates |
| Demo second | 15 frames | 60 frames |
| Game speed | Live mode shows at most 15 frames a second; slower when the simulator cannot keep up (the game moves once a frame) | 59.5 frames a second |
| XADC VAUX3 (`XADC_EXT`) | Read: SW3 moves the paddle, the serial line's A field changes | Tied to 0, because the open place-and-route cannot route the XADC's analog pins yet: SW3's paddle stays at the left, A reads 0. The die temperature (D) still works |
| Flash write (`FLASH_WR`) | On: a new high score is written (kept in `board-state/`) | Off, because flash reading and writing on the real board are not yet verified: the high score is not saved (it is still read at start-up) |
| Ethernet (`ETH_SW`) and microphone (`MIC_SW`) | Both 1: on only with SW13 / SW4. Each costs simulation speed | The same switches. Set the parameter to 0 to keep the part always on |
| microSD card | The `sdcard/` folder as a FAT16 image | A card you prepare (see above) |

Measured speed of board simulation (2026-12-09, development PC, other sessions running): with the Ethernet and the microphone off, about
7 to 11 frames a second from the command line and 15.6 in live mode without a VCD; with the Ethernet on, 1.3 to 3.0 frames a second.
On 2026-12-12 (report 74), after the brick map became 16 words of 40 bits and the board simulator's settings became one watched counter
(U-11), the command line reached 1.42 million clocks a second, about 16 frames a second (it was 1.11 million, about 12, before both).
Board Simulation's target is 15 frames a second. The project asks for a profile-guided Verilator build (`board_pgo=1` in `similera.proj`; Board Simulation > Live options): the first
build takes about 45 s longer, and the simulation then runs about 10 to 19 % faster, with the same results. Set it to 0 for a plain build. The bundle's copy of this sample ships that program built (`prebuilt\`,
made by the bundle script): an unchanged copy simulates without a build; after a change to the design, SIMILERA builds it on this PC.

## Build results

Built on 2026-12-11 with SIMILERA's open flow (Yosys, nextpnr-himbaechel, openXC7 bundle rc.4) for the xc7a100tcsg324-1, `SIM = 0`. Measured from the build's logs; the board itself has not been run yet.

| Resource | Used | Of | |
|---|---|---|---|
| SLICE_LUTX | 13 932 | 63 400 | 22% |
| SLICE_FFX | 6 901 | 126 800 | 5% |
| RAMB36E1 | 5 | 135 | 3% |
| RAMB18E1 | 9 | 270 | 3% |
| DSP48E1 | 4 | 240 | 1% |

Timing: `clk` (25 MHz) reaches 63.5 MHz; the Ethernet's 50 MHz clock reaches 76.3 MHz. Synthesis about 45 s, place and route 6.5 to 20 min
on the development PC (it varies from run to run).

An earlier attempt at 100 MHz did not close timing (30 to 71 MHz over five runs), so the board build runs the design at 25 MHz (see "Board
simulation and the real board").

## Board test

Run on 2026-12-12 on a Nexys A7-100T. The bitstream was built from this folder with the SIMILERA bundle of 2026-12-12 (`clk` reached
64.4 MHz, the Ethernet's clock 102.9 MHz) and loaded into the FPGA's configuration memory (not the flash) with `similera-cli program`.

| Feature | Result |
|---|---|
| VGA picture, the game running | Works |
| Buttons (paddle, ball speed, missile) | Work |
| SW2: the paddle follows the tilt | Works |
| SW4: microphone level on LED7..LED0, a loud sound fires a missile | Works |
| SW1 beep, SW14 autopilot, serial line, logo from the microSD card, Ethernet, flash high score | Not checked |

## Artwork

© 2026 Sajid Muhaimin Choudhury (SajidLab). Licensed under CC BY-NC-ND 4.0.

This licence covers the two pictures `sdcard/SIMILERA.BMP` and `sdcard/SAJIDLAB.BMP`, and `logo_rom.mem` and `logo_pal.mem` (the SIMILERA picture in another form), and is explained in `LICENSE-ARTWORK.txt`; the rest of the sample is under the Apache License, Version 2.0.
