# Lab station

Copyright (c) 2026 Sajid Muhaimin Choudhury.

A sample project of SIMILERA for the Digilent Nexys A7-100T (FPGA part `xc7a100tcsg324-1`), written in Verilog.

**Status:** Run on a real Nexys A7-100T on 2026-12-12: the dashboard, the buttons, the 7-segment display, the tilt, the temperature alarm and the microphone work (see "Board test"). The other features have not been checked on the board yet.

## What the design does

An instrument dashboard on a 640x480 VGA screen that uses every part of the board at once: buttons, switches, LEDs, the 7-segment display,
the two RGB LEDs, VGA, the serial line, a PS/2 keyboard, the accelerometer, the temperature sensor, the FPGA's XADC, the microphone, the
audio output, the Pmod ports JA and JD, the microSD card, the Quad-SPI flash and Ethernet.

The screen has a title bar (a logo read from the microSD card, and the station's status) and six tiles:

1. **Temperature** (ADT7420 sensor): the value, the alarm, and a trend of the last 52 demo seconds (20.0 to 34.3 degrees C).
2. **Tilt** (ADXL362 accelerometer): a bubble level and x / y / z bars; x and y minus the tare.
3. **Microphone**: the level history (one point a frame) and the sound's frequency (zero crossings counted over 10 ms).
4. **XADC**: the VAUX3 input (a trace and the voltage, 0 to 1 V) and the FPGA's die temperature.
5. **Ethernet**: link state, frames received and sent, the board's address, the last command.
6. **Switches and ports**: the 16 switches, the five buttons, the Pmod JD pins, the last key's scan code, the number of serial lines sent.

A "demo second" is a fixed number of frames (60 on the board, 15 in board simulation); the temperature trend, the serial line and the
Ethernet status move once a demo second.

## Files

| File | What it is |
|---|---|
| `lab_station.v` | Top module: video, text RAM (80x40 characters), the six tiles, LEDs, 7-segment, serial line, status for the Ethernet |
| `dm_io.v` | Accelerometer (SPI), temperature sensor (I2C), XADC, microphone (PDM, with the sign output used for the frequency), PS/2 receiver, serial transmitter, 7-segment scan |
| `dm_video.v` | VGA timing: the board's 640x480 at 60 Hz, or SIMILERA's fast 320x240 simulation mode in Board Simulation (`SIM`), with the pixel in the dashboard's 640x480 layout (every second pixel in simulation) |
| `dm_sdfat.v` | microSD card in SPI mode: start-up, MBR, FAT16 root folder, one file read with CMD18 / CMD12 |
| `dm_qspi.v` | Quad-SPI flash in single-line mode through STARTUPE2: read 4 bytes, or erase a sector and program 4 bytes |
| `dm_eth.v` | RMII Ethernet: 50 MHz from an MMCM, PHY reset, link check over SMI, ARP, ping, UDP commands in, UDP status out |
| `lab_station.xdc` | Pin constraints, made from SIMILERA's board pack for the Nexys A7-100 (by a script that is not part of this folder) |
| `tb_lab_station.sv` | The testbench for Run Simulation (see "Open and run it in SIMILERA") |
| `similera.proj` | The SIMILERA project file (top module, part, constraints, testbench, simulation time limit) |
| `sdcard/` | The files for the microSD card: `SIMILERA.BMP`, `SAJIDLAB.BMP`, `CONFIG.TXT` (`ALARM=30`) |
| `LICENSE-ARTWORK.txt` | The licence of the two logo pictures (see "Artwork" below) |

The modules in `dm_sdfat.v`, `dm_qspi.v`, `dm_eth.v`, `dm_video.v` and `dm_io.v` are the same as in SIMILERA's Logo breaker sample, except that this
`dm_io.v` adds the sign output to the microphone block. Each Verilog file starts with comments that explain the module, its timing and its
pins.

## Board controls

### Inputs

| Control | What it does |
|---|---|
| BTNL / BTNR / BTNU / BTND | Select a tile (yellow border); its value is shown on the 7-segment display |
| BTNC | Hold the traces (press again to release) |
| CPU RESET | When released: clear the traces and the tare, and release the hold |
| SW1 | Alarm sound on |
| SW4 | Microphone on |
| SW13 | Ethernet on |
| Other switches | Shown in tile 6 (and on the 7-segment display in tile 6) |

PS/2 keyboard (scan code set 2, key presses):

| Key | What it does |
|---|---|
| T | Tare: take the present tilt as level |
| 0..9 | Two digits in a row set the alarm temperature (each digit shifts in: the alarm becomes (old ones digit) x 10 + the new digit) |
| S | Save the alarm and the tare in the flash; only when the parameter `FLASH_WR` is 1 (board simulation), see below |
| L | Load the other logo from the card (once the card is idle and its file system was read) |

### Outputs

| Output | What it shows |
|---|---|
| LED15..LED13 | The selected tile, 1 to 6, as a binary number |
| LED12 | Off |
| LED11 | A logo was read from the card |
| LED10 | Hold |
| LED9 | Alarm (temperature at or above the alarm) |
| LED8 | Ethernet link up |
| LED7..LED0 | Microphone level (a bar, LED0 first) |
| RGB LED 1 (LED16) | Red: alarm; green: no alarm; blue added while holding |
| RGB LED 2 (LED17) | The tilt as a colour: x red, y green, z blue |
| 7-segment | The selected tile's value: 1 temperature with one decimal and C; 2 x and y tilt; 3 microphone level and frequency in Hz; 4 VAUX3 in volts (0.mmm); 5 Ethernet frames received and sent; 6 the switches as a decimal number |
| VGA | The dashboard, 640x480 |
| Audio output | A 1 kHz tone while the alarm is on, with SW1 |
| JA1 | Toggles every demo second |
| JA2 / JA3 / JA4 | Link up / hold / alarm |
| JD1..JD4 | Inputs; shown in tile 6 |

### Serial line (USB-UART)

115 200 baud, 8 data bits, no parity, 1 stop bit; the board only sends (nothing typed on the PC is read). One CSV line a demo second, for
example:

```
LS,F00123,X+012,Y-003,Z+064,T+25.0,V2048,M000,Q00000,A30
```

F frame number, X Y tilt minus the tare and Z tilt (64 = 1 g), T temperature in degrees C (` --.-` while the sensor does not answer), V the
XADC VAUX3 code (0 to 4095 for 0 to 1 V), M microphone level, Q frequency in Hz, A alarm in degrees C.

### Ethernet (with SW13 on)

- The board is 192.168.1.10 (MAC 02:00:00:00:00:0A). It answers ARP and ping (requests of up to 86 bytes of ping data).
- A UDP packet to port 5006 is a command; its first data byte: `1` to `6` selects a tile, `H` toggles the hold. Tile 5 shows the last
  command byte in hex.
- Once a demo second the board sends a UDP packet from port 5005 to 192.168.1.1, port 5005, MAC 02:00:00:00:00:01 (fixed; no ARP
  lookup). Its data is `SIMILERA` and 16 bytes: frame number (2), demo second (2), the ADT7420 register (2), x, y, z tilt (3), microphone
  level (1), XADC VAUX3 code (2), frequency in Hz (2), alarm (1), flags (1: bit 3 alarm, bit 2 hold, bit 1 link, bit 0 logo read).
  Whether a real PC with another MAC address receives it: Not verified.
- For the real board: connect the board's Ethernet port to a PC whose wired adapter has an address in 192.168.1.x (for example
  192.168.1.1).
- The link is checked only until it is first up. Switching SW13 off stops the Ethernet; it is not reset when SW13 goes on again.

### Quad-SPI flash

The calibration is kept at address FF0000h of the flash: A5h, the alarm (0 to 99), tare x, tare y. It is read when the design starts; if
it is there, its alarm and tare are used (the title bar shows `FLASH CAL OK`, else `NO CAL`). The S key writes it only if the parameter
`FLASH_WR` is 1 (board simulation). The board build never writes it.

### The alarm

The alarm starts at 30 degrees C. The flash's calibration replaces it. Otherwise `CONFIG.TXT` on the card sets it, unless an alarm was
typed on the keyboard before the file was read. Typed digits always change it.

## Open and run it in SIMILERA

SIMILERA writes `build/`, `runs/` and `board-state/` into the project folder, so work on a copy of this folder.

1. **File > Open Project...** (Ctrl+O) and choose the folder. `similera.proj` sets the top module `lab_station`, the part
   `xc7a100tcsg324-1` and the constraints `lab_station.xdc`.
2. **Board Simulation** (toolbar, or Window > Board Simulation) shows the board. Press **Simulate** to run for the time set in "Run for",
   or **Live** to run until **Stop**. With **Set inputs** on, a click on a switch toggles it and a click on a button presses it.
   - The board simulator defines `SIMILERA_BOARD_SIM`, so `SIM`, `XADC_EXT` and `FLASH_WR` are 1.
   - The `sdcard/` folder becomes the simulated card (a FAT16 image). The flash's contents (the calibration) stay in `board-state/` between
     runs.
   - The buttons are read once a frame: a press must last at least one frame (3.3 ms of simulated time).
   - SW13 and SW4 slow the simulation down; leave them off unless you need the Ethernet or the microphone.
   - From the command line: `similera-cli board-sim <copy of this folder> --run 40ms --engine verilator --run-sim --bundle <bundle>`.
3. **Run Simulation** (Flow menu, F5) compiles and runs the project's testbench. It does not define `SIMILERA_BOARD_SIM`, so `SIM`,
   `XADC_EXT` and `FLASH_WR` are 0 unless the testbench sets them. `tb_lab_station.sv` sets `SIM = 1` and runs 38 ms with no card and a
   blank flash. It checks the VGA timing and colours, the 7-segment scan, the start-up tile, BTNR selecting tile 2, and the first CSV
   line with the default alarm of 30. It ends with `TB RESULT: PASS (12 checks)` (about 2.3 min on the development PC). The project
   allows 600 s (`sim_timeout_s` in `similera.proj`). The VCD holds a few slow pins only. The card, flash and Ethernet are covered by
   board simulation instead.
4. **Run Synthesis** (F6), **Run Implementation** (F7) and **Generate Bitstream** (F8) build the design for the board (`SIM = 0`,
   `XADC_EXT = 0`, `FLASH_WR = 0`). Each step runs the earlier ones first if needed.
5. **Program Device** loads the bitstream into the FPGA's configuration memory (SRAM). It is lost at power-off; SIMILERA does not
   program the flash.

## Preparing the microSD card for the real board

The design reads the card once, when it starts (and again for a logo when you press L). Insert the card before you program the board.

1. Use an SDHC microSD card. The design addresses the card in blocks; an older standard-capacity card (2 GB or less) is read wrongly.
2. The card needs an MBR partition table whose **first** partition is FAT16 (partition type 04h, 06h or 0Eh). FAT32 and exFAT are not read,
   and neither is a card formatted without a partition table. FAT16 volumes are limited in size (at most 4 GB), and SDHC cards are larger
   than 2 GB, so you may have to create a smaller first partition; Windows calls FAT16 "FAT" in its format dialog. (These limits are general
   facts about FAT16, not taken from this sample.)
3. Copy the files inside `sdcard/` (`SIMILERA.BMP`, `SAJIDLAB.BMP` and `CONFIG.TXT`) to the card's root folder. Do not copy
   `LICENSE-ARTWORK.txt`; it stays with the project. Sub-folders are not searched.
4. Copy the files onto a freshly formatted card: the design does not follow the FAT chain, so a file must lie in one piece on the card.

`CONFIG.TXT` holds `ALARM=30`. The design takes the first one or two digits after an `=` as the alarm; the name before the `=` is not
checked.

The title bar's `CARD` and `CONFIG` words say what happened (from the source):

| Situation | Title bar | Effect |
|---|---|---|
| All files read | `CARD OK`, `CONFIG OK` | The logo shows; the alarm comes from `CONFIG.TXT` (see "The alarm") |
| No card, or a card that does not answer | `CARD NO CARD`, `CONFIG ...` | No logo, no `CONFIG.TXT`. A card inserted later is not seen until the board is programmed again |
| Not FAT16 | `CARD NOT FAT`, `CONFIG ...` | No logo, no `CONFIG.TXT` |
| The logo file is missing | `CARD NO FILE` | No logo; `CONFIG.TXT` is still read |
| The logo file is not a usable BMP | `CARD BAD BMP` | No logo; `CONFIG.TXT` is still read |
| A read error | `CARD READ ERR` | No logo; `CONFIG.TXT` is still tried |
| `CONFIG.TXT` is missing | `CONFIG NONE` | The alarm stays 30 (or the flash's value) |
| `CONFIG.TXT` has no digit after an `=` | `CONFIG BAD` | The alarm stays 30 (or the flash's value) |

The first logo is always `SIMILERA.BMP`; the L key switches between the two. Your own logos: 16 colours (4 bits a pixel), uncompressed,
BITMAPINFOHEADER (a 40-byte header), at most 320x128 pixels, rows stored bottom-up (the usual BMP order), with the same two names.

## Board simulation and the real board

| | Board Simulation | Real board (board build) |
|---|---|---|
| Video (`SIM`) | `SIM = 1`: the same dashboard at half size in SIMILERA's 320x240 simulation mode, a pixel every clock, 360 x 250 = 90 000 clocks a frame (`dm_video.v`; Board Simulation's zoom shows it at the board's size, the text as on the board, the logo and thin lines coarser) | `SIM = 0`: 640x480 at about 59.5 frames a second (25 MHz pixel clock) |
| Design clock (`CLK_HZ`) | 100 MHz (the board's CLK100MHZ, as given) | 25 MHz from an MMCM (CLK100MHZ x 10 / 40): one pixel a clock. The serial line, sensor buses, microphone, tone and card clocks are set from `CLK_HZ`, so they run at the same rates |
| Demo second | 15 frames | 60 frames |
| XADC VAUX3 (`XADC_EXT`) | Read: tile 4's trace and voltage follow the input | Tied to 0, because the open place-and-route cannot route the XADC's analog pins yet: tile 4's trace and voltage, and the serial line's V field, show no real measurement (on a Nexys A7-100T the V field read about 1115 on 2026-12-29, not 0). The die temperature still works |
| Flash write (`FLASH_WR`) | On: the S key saves the calibration (kept in `board-state/`) | Off, because flash reading and writing on the real board are not yet verified: the S key does nothing (the calibration is still read at start-up) |
| Ethernet (`ETH_SW`) and microphone (`MIC_SW`) | Both 1: on only with SW13 / SW4. Each costs simulation speed | The same switches. Set the parameter to 0 to keep the part always on |
| microSD card | The `sdcard/` folder as a FAT16 image | A card you prepare (see above) |

Measured speed of board simulation (2026-12-09, development PC, other sessions running): from the command line with a VCD, 1.02 to 1.08
million cycles a second, about 3.1 frames a second; in live mode without a VCD, 4.4 frames a second; with the Ethernet on, 0.36 million
cycles a second. On 2026-12-12 (report 74) the dashboard moved to the half-size 320x240 simulation mode (3.7 times fewer clocks a
frame) and the board simulator's settings to one watched counter (U-11); Board Simulation's target is now 15 frames a second. The project asks for a profile-guided Verilator build (`board_pgo=1` in `similera.proj`; Board Simulation > Live options): the first
build takes about 45 s longer, and the simulation then runs about 10 to 19 % faster, with the same results. Set it to 0 for a plain build. The bundle's copy of this sample ships that program built (`prebuilt\`,
made by the bundle script): an unchanged copy simulates without a build; after a change to the design, SIMILERA builds it on this PC.

## Build results

Built on 2026-12-11 with SIMILERA's open flow (Yosys, nextpnr-himbaechel, openXC7 bundle rc.4) for the xc7a100tcsg324-1, `SIM = 0`. Measured from the build's logs; the board itself has not been run yet.

| Resource | Used | Of | |
|---|---|---|---|
| SLICE_LUTX | 9 951 | 63 400 | 15% |
| SLICE_FFX | 5 895 | 126 800 | 4% |
| RAMB36E1 | 6 | 135 | 4% (the logo frame buffer, the text RAM) |
| RAMB18E1 | 0 | 270 | 0% |
| DSP48E1 | 7 | 240 | 2% |

Timing: `clk` (25 MHz) reaches 62.4 MHz; the Ethernet's 50 MHz clock reaches 109.5 MHz. Synthesis about 45 s, place and route about
4 min on the development PC.

## Board test

Run on 2026-12-12 on a Nexys A7-100T. The bitstream was built from this folder with the SIMILERA bundle of 2026-12-12 (`clk` reached
60.4 MHz, the Ethernet's clock 95.2 MHz) and loaded into the FPGA's configuration memory (not the flash) with `similera-cli program`.

| Feature | Result |
|---|---|
| VGA dashboard | Works |
| Buttons (tile select, BTNC hold) | Work |
| 7-segment: the selected tile's value | Works |
| Tilt: RGB LED 2's colour | Works |
| Temperature alarm (LED9, RGB LED 1 red) | Works |
| SW4: microphone level on LED7..LED0 | Works |
| Quad-SPI flash | The title bar shows `NO CAL` (the board's flash holds no calibration, as expected) |
| SW1 tone | Not checked (no audio device at hand) |
| Serial line, Ethernet, logo from the microSD card | Not checked |

## Artwork

© 2026 Sajid Muhaimin Choudhury (SajidLab). Licensed under CC BY-NC-ND 4.0.

This licence covers the two pictures `sdcard/SIMILERA.BMP` and `sdcard/SAJIDLAB.BMP` and is explained in `LICENSE-ARTWORK.txt`; the rest of the sample is under the Apache License, Version 2.0.
