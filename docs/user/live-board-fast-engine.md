# Live board runs and the simulator Celox

Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

**Status (2027-01-01): in SIMILERA Web since the update of 2026-12-29, and in SIMILERA Lab from 2.0.0 on; Icarus stays the default.** The short form of this page is in the program: Help > Help Topics > Live board runs and
their speed.

**Celox** is an open-source simulator by the Celox project (https://github.com/celox-sim/celox, MIT or Apache-2.0). SIMILERA uses a slightly changed copy of version 0.19.0
and adds the check of the design, the loop that drives the clock, and the board. Until 2.0.0 the browser showed it under the name SimileraWeb.

## 1. A live run

1. Open your project and choose **Board Simulation**.
2. Press **Live**. The design runs until you press **Stop**.
3. Click switches and buttons on the board picture. The LEDs and the display follow.

The text beside Stop shows how much board time is simulated in one second. A real board does 1 s per second.

## 2. Choosing the simulator

At the start of the row above the board, and in the ribbon's **Board Sim** tab, there are three names:

| Simulator | Use |
|---|---|
| **Icarus** | Icarus Verilog, for every design; chosen at the first start |
| **Celox** | much faster live runs, for the kinds of design it was compared with Icarus Verilog for |
| **Verilator** | live runs and Simulate, compiled first (some seconds); greyed out in SIMILERA Web |

In SIMILERA Lab, Celox is a program in the folder `celox` of the tools and starts at once. In SIMILERA Web it is loaded in the background after the window has appeared (about 5 MB compressed). Until it has arrived, its button is grey, with a
progress line under the name (the percentage is in the tooltip); everything else works meanwhile. Your choice is kept for the next time.

Choose Celox, press **Live** and look beside Stop:

| Text | Meaning |
|---|---|
| Celox | the design runs in Celox |
| Icarus (Celox not used) | Icarus Verilog runs the design as before; point at the text to read the reason |

## 3. When Icarus runs the design instead

The design is checked before each run. Celox is used only for the kinds of design that were compared with Icarus Verilog.

| Reason | What you can do |
|---|---|
| An unknown value (x) can appear while the design runs: a memory address or a bit select that can be out of range, a division by a value that can be 0 | make the memory as large as its address allows, or limit the index |
| A `#` delay in the design | delays belong in a testbench; hardware ignores them |
| `=` in a clocked block for a signal the block also reads | use `<=` in clocked blocks |
| A signal read in a combinational block before it is set | give every signal a value at the start of the block |
| An inout port | nothing; Icarus is the right simulator here |
| A signal is held with Force | remove it from the Force row |
| The design does not use the board clock | nothing; such a design has little to speed up |

Two small differences from Icarus are intended: an `always @*` block shows its value from the start (Icarus shows x until one of its inputs changes; the board has the value), and an input
that changes exactly at a clock edge is taken after that edge.

## 4. Which parts of the board the browser simulates (2.0.0)

The LEDs, the RGB LEDs, the seven-segment display, the buttons, the switches, the serial lines and the VGA picture, with Icarus and with
Celox. A design that uses another part (sensor, audio, microphone, SD card, Ethernet, Pmod) still runs; a message names what is left out.

- **RGB LEDs** show their average brightness when the design switches them fast (PWM).
- **Serial Monitor:** shows what the design sends. Text is sent with **Simulate**, not during a live run.
- **VGA:** the picture is beside the board; double-click it for the large one. Celox shows some of the pictures and leaves the others out,
  so that the design keeps its speed.

## 5. Limits

- The run is never faster than the real board.
- Every output change is recorded. A design that changes its outputs all the time (very fast display scan, PWM) runs slower, and its run can reach the
  size limit of the waveform file (200 MB unless the project sets `board_vcd_cap_mb`) after a few minutes. In the browser it then stops with
  SIM-004; press Live again. In SIMILERA Lab, Celox starts the file again and the run goes on; the part before is gone.
- Simulate and testbenches always use Icarus Verilog.
- A simulation is not a test on the board.
- If a live run looks wrong, choose Icarus and run it again. Please report a difference together with the project.

Speeds and tests: `docs/research/83-web-fast-engine-trial.md`. Licences: `flow/fast/LICENSES.txt` and `flow/fast/SOURCE.txt` of the web build; `LICENSES.txt` and `SOURCE.txt` in the folder `celox` of SIMILERA Lab's tools.
