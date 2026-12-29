# Live board runs and the simulator SimileraWeb of SIMILERA Web

Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

**Status (2026-12-29): part of SIMILERA Web since the update of 2026-12-29; Icarus stays the default.** The short form of this page is in the program: Help > Live board runs and
their speed.

## 1. A live run

1. Open your project and choose **Board Simulation**.
2. Press **Live**. The design runs until you press **Stop**.
3. Click switches and buttons on the board picture. The LEDs and the display follow.

The text beside Stop shows how much board time is simulated in one second. A real board does 1 s per second.

## 2. Choosing the simulator (SIMILERA Web only)

At the start of the row above the board, and in the ribbon's **Board Sim** tab, there are three names:

| Simulator | Use |
|---|---|
| **Icarus** | Icarus Verilog, for every design; chosen at the first start |
| **SimileraWeb** | much faster live runs, for the kinds of design it was compared with Icarus Verilog for |
| **Verilator** | greyed out: only in SIMILERA Lab |

SimileraWeb is loaded in the background after the window has appeared (about 5 MB compressed). Until it has arrived, its button is grey, with a
progress line under the name (the percentage is in the tooltip); everything else works meanwhile. Your choice is kept for the next time.

Choose SimileraWeb, press **Live** and look beside Stop:

| Text | Meaning |
|---|---|
| SimileraWeb | the design runs in SimileraWeb |
| Icarus (SimileraWeb not used) | Icarus Verilog runs the design as before; point at the text to read the reason |

## 3. When Icarus runs the design instead

The design is checked before each run. SimileraWeb is used only for the kinds of design that were compared with Icarus Verilog.

| Reason | What you can do |
|---|---|
| An unknown value (x) can appear while the design runs: a memory address or a bit select that can be out of range, a division by a value that can be 0 | make the memory as large as its address allows, or limit the index |
| A `#` delay in the design | delays belong in a testbench; hardware ignores them |
| `=` in a clocked block for a signal the block also reads | use `<=` in clocked blocks |
| A signal read in a combinational block before it is set | give every signal a value at the start of the block |
| An inout port, or a board part such as a sensor or the SD card | nothing; Icarus is the right simulator here |
| A signal is held with Force | remove it from the Force row |
| The design does not use the board clock | nothing; such a design has little to speed up |

## 4. Limits

- The run is never faster than the real board.
- Every output change is recorded. A design that changes its outputs all the time (very fast display scan, PWM) runs slower, and its run can reach the
  size limit of the waveform file (200 MB unless the project sets `board_vcd_cap_mb`) after a few minutes. It then stops with SIM-004; press Live again.
- Simulate and testbenches always use Icarus Verilog.
- A simulation is not a test on the board.
- If a live run looks wrong, choose Icarus and run it again. Please report a difference together with the project.

Speeds and tests: `docs/research/83-web-fast-engine-trial.md`. Licences: `flow/fast/LICENSES.txt` and `flow/fast/SOURCE.txt` of the web build.
