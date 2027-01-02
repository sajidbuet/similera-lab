<!-- Copyright (c) 2026 Sajid Muhaimin Choudhury. "Explain this step" texts of the flow stages (spec 43, GS-12). Own words, student level. -->
<!-- Format: "## key" starts an entry; the fields title, what, tools, reads, writes, time, tip start at column 0 and may continue on the following lines. -->
<!-- A test (core/src/steps.rs) checks that every step of the flow has an entry. Times are measured on one PC (MINI-CPU, 2026-12-03, other programs were -->
<!-- running): docs/research/measurements/gui-specs/gs12/verbosity-mini-cpu.txt and gs14b/NOTES.md; they are examples, not promises. -->

## simulate
title: Run Simulation
what: Compiles your design and your testbench with Icarus Verilog and runs the simulation. The testbench drives the inputs and checks the outputs; its last line says PASS or FAIL. This tests how your code behaves, not whether it fits in the chip.
tools: iverilog (compiles), vvp (runs the compiled model)
reads: the design sources and the testbench (Simulation Sources)
writes: build/sim.vvp (the compiled model) and build/sim.vcd (the waveform dump the Simulation view shows)
time: Under a second for a small design (MINI-CPU: iverilog 0.3 s, vvp 0.1 s).
tip: A failing check names the signal and the time. Open the Simulation view and look at that moment.

## waveform
title: Waveform Simulation
what: Turns the input traces you drew in the Waveform view into a testbench, runs your design with it in Icarus Verilog, and draws the outputs next to your inputs.
tools: iverilog, vvp
reads: the design sources and the drawn input traces
writes: build/vwf_tb.sv (the generated testbench), build/vwf.vvp and build/vwf.vcd
time: Under a second for a small design.
tip: X and Z values you draw are driven into the design as unknown and high-impedance, so you can see what an unconnected input does.

## lint
title: Check Design (Lint)
what: Reads your design with Yosys and looks for mistakes that simulation often hides: a signal that is not assigned in every branch (a latch or a logic loop), a signal driven from two places, a width or case warning, and a # delay in a plain Verilog file that synthesis would ignore. It does not build anything.
tools: yosys
reads: the design sources
writes: a step in the run folder (runs/<id>/) with the raw output; the findings appear in Messages with the Lint chip
time: About half a second for a small design (MINI-CPU: 0.4 s).
tip: Lint is advice. The flow runs without it unless you turn on "Run lint automatically before synthesis" in Settings.

## synthesize
title: Run Synthesis
what: Yosys turns your design into the parts the chip is made of: look-up tables (LUTs), flip-flops, carry chains and block memories. It optimises the logic and writes the result as a netlist. This is the first step that cares about whether your code can become hardware.
tools: yosys
reads: the design sources
writes: build/synth.ys (the script it ran), build/<top>.json (the netlist), build/stat.txt (cell counts), build/yosys.log
time: About 5 to 10 seconds for MINI-CPU (5.0 s alone; 7.8 to 10.8 s in the full build while other programs ran).
tip: The Reports tab shows how many LUTs and flip-flops were used. The Build Log keeps every line Yosys printed.

## implement
title: Run Implementation
what: nextpnr places each LUT and flip-flop on the chip and routes the wires between them, using the chip database of your part and the pin assignments of your constraints file. It then reports the highest clock frequency (Fmax) the placed design can reach and compares it with the frequency you asked for.
tools: nextpnr-himbaechel
reads: build/<top>.json, your constraints file, the chip database of the part
writes: build/<top>.fasm (the bit-level result), build/<top>_report.json (timing paths), build/pnr.log
time: About 10 seconds for MINI-CPU (9.6 to 12.6 s in four runs).
tip: nextpnr's timing is its own estimate, not the vendor's. Use it to compare designs and to find slow paths, not as a sign-off number.

## bitstream
title: Generate Bitstream
what: fpga-as converts the bit-level result of implementation into the bitstream file that the chip loads, using the Project X-Ray database for the part. For the Tang Nano boards, gowin_pack does this with the chip data of Project Apicula, and the file ends in .fs.
tools: fpga-as (Tang Nano: gowin_pack)
reads: build/<top>.fasm and the X-Ray data folder of the part (Tang Nano: build/<top>_routed.json and Apicula's chip data)
writes: build/<top>.bit (Tang Nano: build/<top>.fs)
time: About one second (0.8 to 1.3 s for MINI-CPU).
tip: The file size says nothing about the design: it is fixed for the Nexys A7-100T (3,825,892 bytes) and about 2 MB for the Tang Nano 9K.

## program
title: Program Device
what: openFPGALoader first asks the board which chip it is (a read-only question) and checks it against your project's part. Only then does it load the bitstream into the chip's SRAM. SRAM is volatile: the design is gone when the board loses power. Writing the board's flash memory is not part of this version.
tools: openFPGALoader
reads: build/<top>.bit (Tang Nano: build/<top>.fs)
writes: nothing on your computer; the loaded design runs in the chip until power-off
time: About 5 to 8 seconds (5.4 s and 7.8 s in two loads of MINI-CPU).
tip: If the board is not found or cannot be opened, Check Environment (Tools menu) says which of cable, power or USB driver is the cause.
