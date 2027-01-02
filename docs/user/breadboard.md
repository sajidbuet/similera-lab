# The virtual breadboard

Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

**Status (2026-12-31): in SIMILERA 2.0.0-alpha, not released.** The same text in short form is in the program: Help > Help Topics > The virtual breadboard. No wiring drawn here has been built and tried on a real board yet.

Open it with **Breadboard** in the Flow Navigator, or with View > Breadboard.

## 1. Two ways to use it

| | With 74-series chips | Beside a Tang Nano board |
|---|---|---|
| Supply | 5 V supply on the drawing | the 3.3 V pin of the board |
| What runs | the chips, at each click | your Verilog design together with the parts (Simulate, Live) |
| Extra page | **Truth table**, compared with your Verilog | **Pins**, which writes the pin file |
| Example (New Project) | Full adder on a breadboard | 3 LEDs on a breadboard (Tang Nano 4K) |

A project for another board (for example the Nexys A7) has the 5 V supply.

## 2. Drawing

| To do | Mouse or key |
|---|---|
| Place a part | choose it under **Parts**, click on the breadboard; Esc ends |
| Draw a wire | choose a colour, drag from hole to hole (or click both holes) |
| Move a part | drag it |
| Move a wire end, or a leg of a selected LED or resistor | drag the end |
| Turn an LED or resistor round | select it, press R |
| Name, value, colour, chip family | right-click |
| Colour of several wires | select them with Ctrl or Shift, then choose a colour |
| Remove | Delete |
| Undo, redo | Ctrl+Z, Ctrl+Y |
| Zoom, move the drawing | wheel; drag an empty place; double-click shows everything |

Every change is saved at once in `breadboard.json` in the project folder. The **...** menu has the size of the breadboard (30 or 63 columns), the wiring list for the desk, and **Save the drawing as SVG** for a lab sheet.

## 3. Parts

- LED, resistor, push button (with contact bounce on request), slide switch, DIP switch (4 and 8), 7-segment display (1 and 4 digits), TM1638 module.
- Chips: 7400, 7402, 7404, 7408, 7432, 7486, 7483, 74283, 7485, 74138, 74151, 74153, 7447, as 74LS or 74HC. Point at a chip in the list to see its pins.
- The 7483 and the 74283 are both 4-bit adders with **different pins**. The 7483 has + on pin 5 and ground on pin 12.

The pins and functions were taken from the datasheets. The wiring inside the TM1638 module follows published descriptions and was not checked on a module.

## 4. Checks

The **Checks** page names what to correct (messages BB-001 to BB-018). Click a finding to see its place, and **Why?** for the reason and what to do. On the command line: `similera-cli breadboard check <project folder>` and `similera-cli explain BB-006`.

## 5. Chips and Verilog give the same table

1. Name the switches and LEDs like the ports of your module (right-click, Name). Capital letters do not matter; `S0` fits `s[0]`.
2. Open **Truth table** and press **Compare with the Verilog**.
3. Rows that differ are red.

This works for circuits without memory, with up to 10 switches.

## 6. What it does not do

Levels 0 and 1 only: no currents, voltages, heat or chip delays. An input that is left open is shown as not known. Look over the real wiring before you switch on the supply.
