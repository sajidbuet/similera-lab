<!-- Copyright (c) 2026 Sajid Muhaimin Choudhury. Plain-language explanations of SIMILERA messages (spec 43, GS-2 and GS-3). -->
<!-- Own words, student level. Format: "## ID key" starts an entry; the fields title, what, why, fix, example, see, hint start at column 0 -->
<!-- and may continue on the following lines (indent code by two spaces). `see` is a comma separated list of ids. `hint` is the one line -->
<!-- shown under the message in the Messages panel and in the command-line output. A test (core/src/explain.rs) checks that every -->
<!-- id/key the program can raise has an entry, and that every entry belongs to a real id/key. Sources: observed output stored under -->
<!-- core/tests/fixtures and docs/research/measurements/gui-specs/probes; hand-made texts are marked in the fixtures themselves. -->

## YOS-000 summary
title: Synthesis summary line
what: The first stage of synthesis (reading your SystemVerilog) printed a count of the errors and warnings it found, for example "Build succeeded: 0 errors, 2 warnings".
why: The tool always prints this line when it finishes reading the design. It is a total, not a problem by itself.
fix: Nothing to fix for "succeeded". For "failed", look at the Error rows above it: the first error is usually the cause and the rest follow from it.
example: Build failed: 2 errors, 0 warnings
see: YOS-001, YOS-005, YOS-006

## YOS-001 slang-error
title: The design could not be read
what: The SystemVerilog reader (slang) stopped on an error in your source, so synthesis did not start. The message names the file and line.
why: Typical causes are a missing semicolon, a misspelt name, a signal used before it is declared, a port that does not exist, or a construct that cannot be turned into hardware. The final line "Design elaboration failed" is only the consequence of the earlier errors.
fix: Fix the first error in the list, then run again. Double-click the message to open the file at that line, and look at the line above it too: a missing `;` or `end` is reported at the next line.
example: counter.sv:12: ERROR: use of undeclared identifier 'cnt'
see: ICV-001, YOS-007

## YOS-002 latch-inferred
title: A latch was created
what: Synthesis found a signal in combinational logic that keeps its old value in some cases, and built a latch (a level-sensitive memory element) to hold it.
why: Inside always_comb (or always @*) a signal was not assigned in every branch of an if or case. Hardware cannot leave a wire undefined, so it remembers. Latches are rarely what a beginner wants and make timing hard to read.
fix: Give the signal a value in every path: put a default assignment at the top of the block, add an else branch, or add a default case. If you really want memory, use a clocked always_ff register.
example: always_comb begin
    y = 1'b0;          // default, so no latch
    if (en) y = a;
  end
see: YOS-003, YOS-006
hint: A signal is not assigned in every branch of the combinational block: add a default value at the top.

## YOS-003 logic-loop
title: Logic feeds back into itself
what: The tool found a path in which a signal's value depends on itself without passing through a register (a combinational loop).
why: Often an incomplete always_comb: with this tool chain an unassigned branch shows up as a "logic loop" on the signal instead of a latch warning. It can also be a real feedback wire, for example a signal that is computed from itself through other gates.
fix: Assign the signal in every branch (default value at the top of the block), or break the loop with a clocked register.
example: always_comb if (sel) q = d;   // q keeps its value when sel is 0
see: YOS-002, YOS-004
hint: A combinational path feeds itself. Look for an if or case that does not assign every signal in every branch.

## YOS-004 multi-driver
title: Two drivers for one signal
what: Two different parts of the design both try to set the same signal at the same time.
why: A wire can only have one source inside the FPGA. This happens when two assign statements, two always blocks, or an assign and a module output drive the same name.
fix: Keep one driver. If you need to choose between values, use a mux (a conditional or case) in one place. Only pins at the chip boundary may be tri-state.
example: assign y = a;
  assign y = b;   // second driver: conflict
see: YOS-003

## YOS-005 width-expand
title: A value is shorter than its destination
what: A narrower value is used where a wider one is expected, so it is silently padded with zeros on the left.
why: For example a 4-bit counter assigned to an 8-bit signal. Sometimes this is intended, but it also hides mistakes such as a missing bit or an off-by-one in a range.
fix: Make the widths match: declare the signal with the width you mean, or write the padding explicitly with a concatenation such as {4'b0, cnt}.
example: logic [7:0] y;  y = cnt4;   // cnt4 is 4 bits wide
see: YOS-006
hint: Widths do not match. Check that the signal is as wide as you meant, or pad it explicitly.

## YOS-006 case-default
title: A case statement has no default
what: A case statement does not say what to do when none of its branches match.
why: In combinational logic a missing default usually means the output keeps its old value, which creates a latch. In clocked logic it is often harmless but easy to get wrong when new values are added later.
fix: Add a default branch that assigns every output a safe value.
example: case (op)
    2'b00: y = a + b;
    2'b01: y = a - b;
    default: y = 8'd0;
  endcase
see: YOS-002

## YOS-007 timing-control
title: A delay (#) cannot be built in hardware
what: The synthesis step found a time delay such as #5, or a wait on time, in the design file. Simulation understands it, but the FPGA has no way to wait a number of nanoseconds, so synthesis stops with an error. The simulator (Icarus) accepts the same file without complaint.
why: A delay like #5 or <= #3 only tells the simulator to move its time forward. Hardware does not run on simulated time: it has a clock and gates, and every gate already has its own real delay that you cannot set in code. The same is true for initial blocks that depend on timing and for other test-only constructs. They are fine in a testbench but not in the design you synthesize. A design that passes the testbench with delays can therefore still fail here: that is a difference between simulation and synthesis, not a mistake in the tool. Careful: this error only appears for SystemVerilog (.sv) design files. In a plain .v file the Verilog reader ignores delays without any message, so synthesis succeeds, but the hardware has no delay and may behave differently from your simulation.
fix: Remove the delay from the design file and express the behaviour with the clock. To wait N cycles, use a counter that counts to N and then raises an enable. For a pulse of a fixed length, use a counter or a small state machine. For a slower action, divide the clock with a counter and use a clock enable. Keep delays (#) only in testbench files such as tb_*.sv, which are simulated but not synthesized.
example: // simulation only, fails synthesis
  assign #5 y = a & r;
  // hardware version: register the result on the clock
  always_ff @(posedge clk) y <= a & r;
see: YOS-001, ICV-001
hint: Delays like #5 only work in simulation. Remove them from the design and use the clock (a counter or an enable) instead; keep # in testbench files.

## YOS-008 source-warning
title: The synthesis tool warns about a line of your design
what: Yosys read a design file and printed a warning that names the file and the line, for example "non-edge sensitivity on a signal will be synthesized as @* sensitivity". The build goes on; the text of the warning says what Yosys did instead of what you wrote.
why: Yosys reads Verilog for hardware, not for simulation. Some code that the simulator runs one way is built another way: a sensitivity list that misses signals becomes @*, an initial value may be dropped, a construct may be ignored. The simulation and the board can then disagree.
fix: Open the line (double-click the message) and write it the way Yosys says it builds it. For combinational logic use always @* (or always_comb) instead of a list of signals; for registers use always @(posedge clk).
example: always @(x)      // warning: built as @*
  always @*       // the same hardware, and the simulation agrees
see: YOS-002, YOS-001
hint: Read the warning text: Yosys builds this line differently from how it is written.

## YOS-008 tristate-note
title: The synthesis tool notes that its tri-state support is limited
what: Yosys prints "only limited support for tri-state logic" for every line that assigns z. SIMILERA shows the note once per build.
why: The FPGA has no tri-state buffers inside the chip. SIMILERA's synthesis script turns an internal tri-state bus into multiplexer logic before the design check, and a tri-state pin of the board becomes an IOBUF, so a correct design still builds.
fix: Nothing to do when the build succeeds. If it fails with YOS-009, make every tri-state driver of the bus drive all of its bits.
example: assign bus = pc_en ? {4'b0000, pc} : 8'bz;   // drives all 8 bits
see: YOS-009, YOS-004
hint: An Info note: internal tri-state buses are turned into logic.

## YOS-009 bus-drivers
title: A bus has two drivers after its tri-state buffers became logic
what: Synthesis stopped because two drivers set the same bits of one net, for example "Net DUT.acc.in bits [3:0] has two drivers". The drivers are tri-state buffers that Yosys turned into multiplexers, because the FPGA has no tri-state wires inside the chip.
why: Tri-state drivers of different widths on one bus cannot be merged: a 4-bit buffer on bus[3:0] and an 8-bit buffer on the whole bus become two multiplexers that both drive bits 3 to 0. The simulator (Icarus) resolves the z values and accepts the design, so simulation and synthesis disagree.
fix: Make every tri-state driver of the bus drive all of its bits, padding a narrower value with zeros, so that all drivers have the bus's width. Better still for an FPGA: replace the tri-state bus by a multiplexer that chooses the source with the enable signals.
example: // 4-bit driver on an 8-bit bus: breaks synthesis
  assign bus[3:0] = en_pc ? pc : 4'bz;
  // drive all 8 bits instead
  assign bus = en_pc ? {4'b0000, pc} : 8'bz;
see: YOS-004
hint: Give every tri-state driver of the bus the bus's full width (pad with zeros).

## ICV-001 iverilog-syntax
title: The simulator could not compile a file
what: Icarus Verilog stopped on a syntax or elaboration error while compiling your design or testbench for simulation. The message names the file and line.
why: Common causes: a missing semicolon or end, a module name that is not defined, a port connected by the wrong name, or a SystemVerilog feature that needs the -g2012 option or is not supported by this simulator.
fix: Open the file at the reported line and check that line and the line before it. If the module is unknown, check that the file is in the project and its name matches. Fix the first error first; later ones are often follow-ups.
example: tb.sv:12: error: Unknown module type: counter
see: YOS-001

## ICV-002 tb-pass
title: The testbench passed
what: The testbench printed "TB RESULT: PASS" with the number of checks it made.
why: Every check in the testbench compared the design's output with the expected value and none differed. The count shows how many comparisons were made, so a very small number may mean the test is too weak.
fix: Nothing to fix. A pass only shows that the checks you wrote hold; add checks for the cases you care about.
example: TB RESULT: PASS (653 checks)
see: ICV-002

## ICV-002 tb-fail
title: The testbench failed
what: The testbench printed "TB RESULT: FAIL" because at least one check found a difference between the output and the expected value.
why: Either the design has a bug, or the testbench expectation is wrong or reads the output at the wrong time (for example before the clock edge has taken effect).
fix: Read the lines printed just before this one: each reports the time, the value seen and the value expected. Open the waveform at that time and follow the signal back to where it first differs.
example: TB RESULT: FAIL (3 errors)
see: ICV-002

## ICV-010 unknown-module
title: The simulator does not know a module you use
what: A file instantiates a module, but no file given to the simulator defines a module of that name.
why: The file that defines it is not in the project, it is in the project but under Constraints or not as a Verilog file, or the name is spelled differently (names are case sensitive: Counter and counter are two modules).
fix: Check the spelling against the line "module <name>" in the file that should define it. If that file is missing, add it with Add Sources. Instances of FPGA primitives (MMCME2_BASE, BUFG ...) get SIMILERA's own models only for the primitives it knows.
example: tb.sv:12: error: Unknown module type: counter
hint: check the module name's spelling and that its file is in the project
see: ICV-001

## ICV-011 unbound-name
title: A name is used but never declared
what: An expression uses a signal, variable or parameter name that is not declared in this module.
why: Usually a spelling mistake (data_in and datain), a signal that belongs to another module (a module only sees its own ports and signals), or a declaration that comes later in the file than its first use.
fix: Declare the signal in this module (logic [7:0] name;), or correct the spelling. To use a signal of another module, bring it out through a port.
example: m.sv:2: error: Unable to bind wire/reg/memory `b' in `m'
hint: declare the name in this module or correct its spelling
see: ICV-001

## ICV-012 not-a-port
title: An instance connects a port the module does not have
what: In a named connection .q(sig), the name q is not one of the ports of the module being instantiated.
why: The port is spelled differently in the module, it was renamed, or the instance names the wrong module.
fix: Open the module and copy the port names from its port list. New Testbench (right-click the design file in Sources) writes an instance with every port named correctly.
example: m.sv:3: error: port ``q'' is not a port of u.
hint: copy the port names from the module's port list
see: ICV-017

## ICV-013 not-an-lvalue
title: A wire is assigned inside an always block
what: An always or initial block assigns to a signal declared as a wire (or an output without a type, which is a wire). Only variables (reg, logic) can be assigned there.
why: A wire is driven only by an assign statement or by a port. Inside always/initial blocks the target must hold its value between assignments, which a wire cannot.
fix: Declare the signal as logic (output logic y), or drive it with an assign statement outside the block. The next line of the log shows where the signal is declared.
example: m.sv:2: error: 'y' is not a valid l-value for a procedural assignment.
hint: declare it as logic, or use assign outside the always block
see: ICV-001

## ICV-014 declared-twice
title: A name is declared twice
what: The same name is declared twice in one module (for example two "logic t;" lines, or a port that is declared again inside the module).
why: Copy and paste, or an old-style declaration kept after the port list was changed to declare the ports itself.
fix: Delete one of the declarations. The next line of the log shows where the first one is.
example: m.sv:3: error: 't' has already been declared in this scope.
hint: delete one of the two declarations
see: ICV-001

## ICV-015 multiple-drivers
title: A signal is driven from two places
what: A logic signal gets its value from two assign statements, two always blocks, or an assign and an always block at once.
why: Real hardware cannot connect two outputs to one wire; SystemVerilog's logic type does not allow it either. It often happens when the same signal is set in two always blocks.
fix: Drive the signal from one place only: combine the assignments into one always block, or use a multiplexer that chooses between the two values.
example: m.sv:3: error: Variable 'y' cannot have multiple drivers.
hint: give the signal one driver: one assign or one always block
see: YOS-004

## ICV-016 include-missing
title: An include file was not found
what: A `include line names a file the simulator cannot find.
why: The simulator looks for the file relative to the project folder; a file in a subfolder or outside the project is not found by its name alone.
fix: Put the file in the project folder, or write its path from the project folder (`include "src/defs.svh"). Add it to the project with Add Sources so it is archived and opened with the project.
example: top.sv:2: Include file defs.svh not found
hint: put the file in the project folder or write its path from there
see: ICV-006

## ICV-017 port-count
title: An instance has more connections than the module has ports
what: An instance connects its ports by position (no .name), and gives more signals than the module has ports.
why: A port was removed from the module, or the instance lists the wrong signals. Connections by position are easy to get wrong.
fix: Connect by name: s u (.a(a), .y(y)); so that each signal goes to the port named next to it. New Testbench writes the instance this way.
example: m.sv:3: error: Wrong number of ports. Expecting at most 2, got 3.
hint: connect the ports by name: .port(signal)
see: ICV-012

## ICV-018 top-missing
title: The simulation top module was not found
what: The simulator was asked to start from a module (the project's simulation top) that no simulation or design file defines.
why: The testbench file was renamed or removed, or the module inside it has another name than the one the project names.
fix: Make sure the testbench file is under Simulation Sources and that its "module" line matches. Making a testbench with New Testbench sets the simulation top for you.
example: error: Unable to find the root module "tb_counter" in the Verilog source.
hint: check the testbench module name against the project's simulation top
see: ICV-010

## ICV-019 port-width
title: A port is connected to a signal of another width
what: An instance connects a signal that has more (or fewer) bits than the port. The simulator cuts off the extra high bits or fills the missing ones with zeros, and the next line says which.
why: The signal was declared with the wrong range, or a parameter of the module was not set to the width the instance needs.
fix: Make the two widths equal: change the signal's range, pass the parameter (#(.W(8))), or select the bits you mean (.a(data[3:0])).
example: m.sv:3: warning: Port 1 (a) of module s expects 4 bit(s), given 8.
hint: make the signal and the port the same width
see: YOS-005

## ICV-020 syntax-error
title: The simulator stopped on a syntax error
what: The simulator could not read the file: something on this line or just before it is not valid Verilog. It then stops ("I give up").
why: The line reported is where the simulator noticed the problem, which is often one line after the mistake: a missing ";" at the end of the line before, an "end" without a "begin", a "case" without "endcase", or a reserved word (reg, wire, input ...) used as a name.
fix: Look at the reported line and the line before it. Check that every statement ends with ";", that begin/end, case/endcase and module/endmodule come in pairs, and that no name is a reserved word.
example: m.sv:3: syntax error
hint: check the line before it: a missing ; or an unmatched begin/end
see: ICV-001, ICV-022

## ICV-022 sv-keyword-name
title: A SystemVerilog keyword is used as a name
what: A module, port or signal has a name that is a keyword of SystemVerilog, for example sequence, final, logic, bit, int or interface. SIMILERA compiles both .v and .sv files as SystemVerilog, so the simulator reads the name as a keyword and stops with a syntax error at that line.
why: Older Verilog (Verilog-2001) did not reserve these words, so listings written for it may use them as names. SIMILERA reads every source as SystemVerilog (iverilog -g2012) because many course .v files use SystemVerilog syntax.
fix: Rename the module, port or signal everywhere it is used (its declaration, the instances and the testbench), for example sequence to sequence_fsm.
example: module sequence(input clk, input w, output reg z);   // syntax error: sequence is a keyword
  module sequence_fsm(input clk, input w, output reg z);  // fine
hint: rename it, for example sequence to sequence_fsm
see: ICV-020

## ICV-023 init-no-event
title: Outputs may read x from 0 ns: a declaration's initial value is no change
what: A variable gets its starting value in its declaration (reg rst = 1;) and a combinational always @(*) block is in the simulated files. The block runs only when one of its inputs changes, so its outputs can show x from 0 ns until the first change.
why: The simulator sets a declaration's value before time 0, so no value change happens at 0 ns and the always @(*) block does not run then. This is how the simulator works (SIMILERA simulates with SystemVerilog rules); the design itself may be fine. always_comb is different: it runs once at time 0.
fix: Read the outputs after the first change of the inputs, or declare the variable without a value and set it in an initial block after a short delay (for example #1 rst = 1;), which is a change from x. Do not treat the x at the start of the waveform as a fault of the design by itself.
example: reg [3:0] bcd = 0;                 // no change at 0 ns: the decoder's output is x until bcd first changes
  reg [3:0] bcd;  initial #1 bcd = 0;   // a change from x at 1 ns: the decoder runs then
hint: x from 0 ns until an input first changes: not a fault of the design
see: ICV-004

## ICV-021 unknown-system-task
title: A system task does not exist
what: The testbench calls a system task or function (a name that starts with $) that the simulator does not have, so the simulation does not start.
why: Usually a spelling mistake: $displya for $display, $monitr for $monitor.
fix: Correct the name. Common ones: $display, $monitor, $time, $finish, $error, $dumpfile, $dumpvars, $readmemh.
example: tb.sv:12: Error: System task/function $displya() is not defined by any module.
hint: check the spelling of the $ task
see: ICV-020

## ICV-003 sim-timeout
title: The simulation was stopped: it ran too long
what: SIMILERA stopped the simulator because the run passed the time limit (60 s unless the project sets another) without reaching $finish.
why: A testbench without $finish never ends when a clock keeps toggling: the clock always has another edge scheduled. A very long stimulus can also pass the limit.
fix: Add $finish after the last stimulus, for example "#1000 $finish;" at the end of the initial block. If the run really needs longer, raise the limit with the project key sim_timeout_s (0 = no limit) or in Settings > Flow.
example: the simulation was stopped after 60 s without reaching $finish
hint: add $finish after the last stimulus (for example "#1000 $finish;")
see: ICV-004

## ICV-003 sim-dump-cap
title: The simulation was stopped: its waveform file grew too large
what: SIMILERA stopped the simulator because the waveform (.vcd) file passed its size cap (200 MB unless the project sets another) before $finish.
why: Every signal change is written to the file. A testbench without $finish, or a very long run with all signals dumped, fills the disk quickly: a small counter wrote about 144 MB in 10 s.
fix: Add $finish after the last stimulus. If the run is meant to be long, dump fewer signals ($dumpvars(1, tb) dumps only the top level) or raise the cap with the project key sim_vcd_cap_mb.
example: the simulation was stopped because its dump file passed 200 MB without reaching $finish
hint: add $finish after the last stimulus, or dump fewer signals
see: ICV-003

## ICV-004 tb-summary-pass
title: Testbench summary: passed
what: The simulation finished, the testbench reported at least one pass (a "TB RESULT: PASS" line or a line starting with PASS or OK), and no failure of any kind.
why: SIMILERA reads the simulator's output after each run and counts $error, failed assertions, $fatal, memory files not found and lines that start with FAIL, MISMATCH or ERROR. None was found.
fix: Nothing to fix. A pass only shows that the checks you wrote hold: check that the testbench compares every output you care about.
example: Testbench PASSED: TB RESULT PASS (653 checks); $finish at 6.53 us
see: ICV-004

## ICV-004 tb-summary-fail
title: Testbench summary: failed
what: The testbench reported at least one failure: an $error, a failed assertion, a $fatal, a memory file that could not be opened, a line starting with FAIL, MISMATCH or ERROR, or "TB RESULT: FAIL". The summary names the first one; a click opens its line.
why: Either the design gives a different value from the one the testbench expects, or the expectation or the time it is checked at is wrong.
fix: Open the first failure and note its simulation time. In the waveform, put the cursor at that time and follow the signal back to where it first differs from what you expect. Fix the first failure first; later ones often follow from it.
example: Testbench FAILED: 3 $error/assert; first: tb.sv:23: value was 2, expected 3 (at 50 ns); $finish at 100 ns
hint: open the first failure, note its time, and look at the waveform there
see: ICV-005, ICV-006

## ICV-004 tb-summary-none
title: Testbench summary: no checks
what: The simulation ran, but the testbench printed nothing SIMILERA counts as a check: no $error, assert, PASS or FAIL line and no "TB RESULT: PASS" or "TB RESULT: FAIL" line. A testbench made by New Testbench prints "TB RESULT: no checks yet" until you add checks.
why: A testbench that only drives inputs and dumps a waveform is fine for looking at signals, but it cannot tell you whether the design is right; you must read the waveform yourself.
fix: Add checks after each stimulus, for example "if (y !== 4'd9) $error("y is %0d, expected 9", y);" or "assert (y == 4'd9);". Then every run tells you PASS or FAIL.
example: Testbench ran with no checks: no $error, assert, PASS/FAIL line or TB RESULT: PASS/FAIL was printed; $finish at 1 us
hint: add checks such as "assert (y == 4'd9);" so each run says PASS or FAIL
see: ICV-004

## ICV-005 tb-error
title: The testbench reported an error
what: An $error call or a failed assert in your testbench or design ran during the simulation. The message gives the file and line of that statement and the text it printed; the next line of the log gives the simulation time.
why: The condition the check tests was false at that time: the design produced a value the check did not expect.
fix: Open the line, note the time, and look at the signals in the waveform at that time. Check both the design and the expected value in the check.
example: ERROR: tb.sv:23: y is 2, expected 3
see: ICV-004

## ICV-005 tb-fatal
title: The testbench stopped with $fatal
what: A $fatal call ran and ended the simulation at once. The waveform up to that time is still written.
why: Testbenches use $fatal for a failure that makes the rest of the run meaningless, for example a design that never leaves reset.
fix: Open the line, note the time, and look at the waveform up to that time.
example: FATAL: tb.sv:31: counter did not reach 9
see: ICV-004

## ICV-006 readmem-missing
title: A memory file was not found
what: A $readmemh or $readmemb in your sources names a file the simulator cannot open, so the memory keeps its unknown (x) contents. SIMILERA checks the names before the run, and the simulator reports the same problem during the run.
why: The simulator looks for the file relative to the project folder, not relative to the source file that names it. A file kept in a subfolder (for example src/prog.hex) is not found when the source says only "prog.hex".
fix: Write the path from the project folder ("src/prog.hex"), or move the file into the project folder. The message says where a file of that name was found, if one is in the project.
example: cpu.sv:12: memory file "prog.hex" will not be found: the simulator looks for it relative to the project folder; a file of that name is at src/prog.hex
hint: write the path from the project folder, for example "src/prog.hex"
see: ICV-004

## NPR-001 fmax-pass
title: The clock meets its target
what: Place and route reports the highest clock speed the design is estimated to reach, and it is at least the target you asked for.
why: The slowest path from one register to the next is short enough for the clock period you chose. The figure is nextpnr's own estimate; real delays belong to the vendor's timing model, so treat it as a guide.
fix: Nothing to fix. A comfortable margin is good; being just above the target means a small change may break it.
example: Max frequency for clock 'clk': 391.54 MHz (PASS at 100.00 MHz)
see: NPR-001

## NPR-001 fmax-fail
title: The clock is too fast for the design
what: The estimated maximum clock speed is lower than the target you asked for, so some path is too slow for one clock period.
why: A long chain of logic or a slow carry between two registers needs more time than the clock period allows. The estimate comes from nextpnr, not from the vendor's own timing tool.
fix: Look at the critical path in the Reports tab (Timing). Shorten it: split the logic with a register (pipelining), simplify the expression, or lower the clock target in the constraints.
example: Max frequency for clock 'clk': 80.2 MHz (FAIL at 100.00 MHz)
see: NPR-002

## NPR-002 clock-conflict
title: Two clock constraints on one clock
what: The constraints file defines the clock on the same pin or net twice, with different values or in two places, and place and route stopped.
why: The clock was constrained both in the .xdc file (create_clock) and somewhere else, for example a second create_clock line, an old copy of the file, or an extra --freq or .sdc file. Only one definition per clock is allowed.
fix: Keep one create_clock line per clock port. Remove the extra line, or change the period field instead of adding a second definition.
example: ERROR: found multiple clock constraints on net 'clk' (on line 3)
see: NPR-001

## NPR-003 device-full
title: The design does not fit into the FPGA
what: Place and route ran out of a kind of resource: look-up tables, flip-flops, carry cells, block RAM or multipliers. The message names the cell it could not place, or the region it could not make larger; no bitstream is written.
why: The design needs more than the chip has. The usual reasons are a memory that was built from flip-flops because it is read without a clock or cleared by reset, a very wide or very long shift register, a large multiplication or division written with * / or %, or a parameter left at a value meant for a larger board. The carry chains of a large adder must also stand in one piece, so the chip can be full before every look-up table is used.
fix: Open Reports > Synthesis: the cell with the largest count shows what is too large. Give a memory a clocked read and no reset, so that it goes into block RAM; make counters, widths and memories smaller; use one multiplier several times instead of many at once. Then run Synthesis again and compare the counts with the size of the chip.
example: ERROR: Unable to place cell 'q_DFF_Q', no BELs remaining to implement cell type 'DFF'
see: NPR-001
hint: Reports > Synthesis shows which kind of cell is too many; memories belong in block RAM (clocked read, no reset).

## NPR-010 latch-not-possible
title: The design has a latch, which cannot be built
what: The design contains a latch (a memory that is open while its enable is high), and the open place-and-route tool cannot put a latch into this chip, so Implementation stopped.
why: Most often the latch was not intended: an always @(*) block does not assign a signal in every branch of an if or case, so the signal has to keep its old value. Simulation still works, because the simulator can keep any value.
fix: Run Check Design (Lint): it names the signal and the line. Give the signal a value in every branch, or a default at the top of the block. If you want a memory, use a flip-flop: always @(posedge clk) with an if for the enable.
example: ERROR: Unable to place cell '$auto$ff.cc:337:slice$1525', no BELs remaining to implement cell type 'LDCE'
see: YOS-002, LNT-005

## NPR-011 logic-loop
title: Gates feed back into themselves
what: The output of some gates goes back to their own input without a flip-flop in between, so the time through them cannot be calculated, and Implementation stopped.
why: Either a memory is built from gates (an SR latch from two NOR gates), or a combinational block uses its own output, for example count = count + 1 in always @(*). Simulation can show such a circuit working; in the chip its behaviour depends on tiny delays.
fix: Run Check Design (Lint) to find the signal. Put a flip-flop into the loop (always @(posedge clk) with <=). Study an SR latch from gates in Run Simulation or Board Simulation instead of building it for the board.
example: ERROR: Timing analysis failed due to combinational loops.
see: LNT-001, YOS-003

## OFL-001 no-board
title: No board found
what: The programmer could not find a board on USB at all.
why: The board is not powered, its power switch is off, the USB cable is not plugged into the PROG port or is a charge-only cable, or the port or the PC did not detect it.
fix: Check that the board's power switch is on and its power LED lights, use a data cable in the PROG/UART port, try another USB port, then press Detect again.
example: unable to open ftdi device: -3 (device not found)
see: OFL-002
hint: No board was found. Check the USB cable, the power switch and the port.

## OFL-002 wrong-driver
title: The board cannot be opened
what: A board is there, but the programmer could not open it.
why: Two usual causes. Another program already uses the board (a second load running, a serial terminal on the same device); or the USB driver for the JTAG part of the board is not the one the loader needs. The same text can come from either, so try the first fix first.
fix: Close anything else that uses the board and try again. If nothing else is running, run the driver step of the first-run guide: the JTAG interface of the board must use the WinUSB driver (the serial port interface keeps its own driver). Do not change drivers if you are not sure which interface you are changing.
example: unable to open ftdi device: -4 (usb_open() failed)
see: OFL-001
hint: The board is there but cannot be opened: close other programs that use it, else the USB driver of the JTAG interface is wrong.

## OFL-003 unknown
title: The programmer reported something unexpected
what: The loader printed an error this program has no special explanation for. The text of the message is the loader's own line.
why: Typical examples are a file that is not a valid bitstream (for instance a text file chosen by mistake), a board in an unusual state, or a loader option that is not supported.
fix: Read the text of the message. If it says it failed to parse the bitstream, check that you selected the .bit file made by Generate Bitstream. Otherwise see the Build Log for the full output.
example: Error: Failed to program FPGA: Failed to parse bitstream 'led4.bit'
see: HW-004, OFL-002

## HW-001 part-mismatch
title: The board is a different FPGA than the project
what: The program read the chip's identification number from the board and it belongs to a different part than the one the project is set up for. Nothing was loaded.
why: Loading a bitstream built for another part could fail or be rejected by the chip, so the program refuses before it tries.
fix: Check the part in Project Settings. If you have a different board, change the project's board and part and build again. Use the bitstream built for the board that is connected.
see: HW-002
hint: The connected chip is not the project's part: nothing was loaded.

## HW-002 board-unverifiable
title: The board's chip cannot be checked
what: The chip's identification number is not in the list this program knows, so it cannot confirm the board matches the project. Loading is held back until you confirm.
why: The list only holds numbers that were read from real boards. A board of another model, or one whose number has not been recorded, is not on it.
fix: If you are sure the board is the right one, confirm the load explicitly (the command line has --allow-unverified; the Hardware window shows a confirm box). Otherwise do not load.
see: HW-001

## HW-003 bitstream-missing
title: The bitstream file is missing
what: The file you chose to load does not exist or is not a regular file.
why: The build has not run yet, the build step failed earlier, or the path points to a folder or an old project.
fix: Run Generate Bitstream, check that the .bit file appears in the project's build folder, then choose it again.
see: HW-004

## HW-004 load-failed
title: The load failed
what: The programmer started but reported a failure, so the FPGA was not configured.
why: The file is not a valid bitstream for this chip, the board was disconnected or busy, or the driver is wrong. The text under this message is the loader's own explanation.
fix: Read the loader line in the message and the Build Log. Check the cable and that no other program uses the board, rebuild the bitstream, and try again.
see: OFL-002, OFL-003

## HW-005 flash-refused
title: Flash programming is not available yet
what: An option that would write to the board's flash memory was refused. This version only loads the FPGA's temporary memory (SRAM).
why: Flash writing can leave a shared lab board in an unexpected state if something goes wrong, so it is planned for a later version.
fix: Load without the flash option. The design is then active until the board is powered off.

## HW-006 no-fpga-on-chain
title: The board's USB chip answers, but no FPGA does
what: The programmer can open the board's USB programming chip, but nothing answers when it asks the JTAG chain for the FPGA, so there is nothing to load a design into.
why: Usually the board's power switch is off or the board is powered from a source that is not on, or its power-source jumper does not fit the way it is powered (on the Nexys A7: JP3 on USB). A poor USB cable or a loose connection can do the same.
fix: Check that the board's power switch is on and its power LED lights. If the board has a power-source jumper, check that it is set to USB (JP3 on the Nexys A7). The programming-mode jumper of the Nexys A7 does not matter for this: JTAG works at every setting. Unplug and plug the USB cable (use a data cable in the PROG port), then press Detect or Re-check again. Building and simulating work without a board.
example: Jtag frequency : requested 6.00MHz    -> real 6.00MHz   (and no idcode line)
see: OFL-001, OFL-002
hint: The USB chip answers but no FPGA is on the JTAG chain: check the power switch, the power light and the power-source jumper.

## HW-007 loading-not-available
title: This version cannot load a design into this board yet
what: The bitstream for the board was built, but this version of SIMILERA has no loader for the board. Nothing was sent to the board.
why: Building and loading are separate steps, and support for a new board comes in stages. A bitstream is offered for loading only after that was tested on the real board.
fix: Nothing is wrong with the design. The bitstream is in the project's `build` folder.
see: HW-001
hint: The bitstream is built; loading it into this board comes in a later version.

## LDR-002 no-ftdi-channel
title: No programming channel found
what: FTDI's driver is installed, but it lists no Digilent programming channel, so there is nothing to load a design into.
why: The board is not plugged in, its power switch is off, the USB cable only charges (no data), or the port has a problem.
fix: Plug the USB cable into the board's PROG port, switch the board on, use a data cable, then press Detect again. Building and simulating work without a board.
example: LDR-002: the D2XX driver lists no FTDI device
see: OFL-001, LDR-010
hint: No programming channel found: check the USB cable (PROG port), the power switch and the port, then retry.

## LDR-003 ftdi-open-failed
title: The programming channel could not be opened
what: The board's programming channel is listed but the program could not open it for use.
why: Another program already holds it (a second copy of SIMILERA, another programmer, a tool that talks to the same channel).
fix: Close the other program, then press Detect again. If nothing else is running, unplug and plug the USB cable.
example: LDR-003: FT_Open failed (FT_STATUS 3)
see: LDR-002
hint: The programming channel is busy or cannot be opened: close other programs that use the board, then retry.

## LDR-004 mpsse-sync
title: The USB chip did not answer its self-test
what: The program sends the chip a command it must reject and checks the answer. The chip stayed silent or answered something else.
why: The chip was left in an unexpected state by an earlier program, or a different channel than the programming channel was opened.
fix: Unplug and plug the USB cable, wait a few seconds, then press Detect again.
example: LDR-004: MPSSE sync check failed (expected FA AB, got )
see: LDR-009
hint: The USB chip did not answer its self-test: unplug and plug the cable, then retry.

## LDR-005 no-fpga-on-chain
title: The USB chip answers, but no FPGA does
what: The programmer can use the board's USB programming chip, but reading the JTAG chain returns nothing, so there is no FPGA to load.
why: Usually the board's power switch is off, or its power-source jumper does not fit the way it is powered (on the Nexys A7: JP3 on USB). A poor USB cable or a loose connection can do the same.
fix: Check that the power switch is on and the power LED lights. If the board has a power-source jumper, check that it is set to USB (JP3 on the Nexys A7). The programming-mode jumper of the Nexys A7 does not matter for this: JTAG works at every setting. Replug the USB cable, then press Detect again.
example: LDR-005: no device on the JTAG chain (IDCODE read 0x00000000)
see: HW-006, OFL-001
hint: The USB chip answers but no FPGA is on the JTAG chain: check the power switch, the power light and the power-source jumper.

## LDR-006 config-not-done
title: The FPGA did not report DONE
what: The whole bitstream was sent, but the FPGA's DONE signal did not rise afterwards (or its INIT signal never rose before sending).
why: The bitstream was damaged on the way, was built for a different part, or the board lost power or the cable moved during the load.
fix: Build the design again, check that the project's part is the board's part, and load again. If it repeats, copy the log of the run into a bug report.
example: LDR-006: configuration not done after JSTART (IR capture 0x11)
see: LDR-005, LDR-009
hint: The bitstream was sent but DONE stayed low: rebuild, check the part, and load again.

## LDR-007 bitfile-invalid
title: The bitstream file cannot be used
what: The file is not a bitstream the loader understands: it is too short, has no .bit header, or does not contain the configuration sync word.
why: The build did not finish, the file was cut off while copying, or it is a different kind of file.
fix: Build the design again with the Generate Bitstream step and load the .bit file from the project's build folder.
example: LDR-007: the file does not start with the .bit header (a raw .bin or another format?)
see: HW-003
hint: The bitstream file is not a usable .bit file: generate the bitstream again.

## LDR-008 load-cancelled
title: The load was stopped
what: You stopped the load before the whole bitstream was sent.
why: The Cancel button or the stop command was used.
fix: Load again to finish; until then the FPGA may hold a partly loaded design, and switching the board off clears it.
example: LDR-008: cancelled
see: LDR-006
hint: The load was stopped: load again to finish; the FPGA may hold a partial design until then.

## LDR-009 ftdi-io
title: The USB connection failed during the transfer
what: Sending data to the board or reading its answer failed or took too long.
why: The cable was moved or unplugged, the USB port went to sleep, or the PC was busy with another USB device.
fix: Unplug and plug the USB cable, try another port on the PC (not a hub), then press Detect again.
example: LDR-009: FT_Write (0 of 3 bytes) failed (code 4)
see: LDR-004
hint: The USB connection to the board failed: replug the cable, try another port, then retry.

## LDR-010 ftd2xx-missing
title: FTDI's driver library was not found
what: To talk to the board's USB programming chip the program loads FTDI's driver library (ftd2xx.dll) while it runs. Windows could not find it.
why: The library is installed together with FTDI's USB driver. Windows normally installs that driver by itself the first time the board is plugged in; if the PC is offline or the install did not finish, the library is not there yet.
fix: Try, in this order. Step 1: plug the board in with its USB cable and switch it on. With an internet connection, wait a minute or two: Windows Update may install the driver by itself. Then check again (press Detect board in the Hardware window, or run `similera-cli load --detect`). Step 2: if it is still missing, install the driver from FTDI's own page: https://ftdichip.com/drivers/d2xx-drivers/ . Digilent's page for its boards' drivers is reached from https://digilent.com/ . SIMILERA does not include or install these drivers; they are licensed by FTDI. Step 3: if the board still cannot be opened, see Help > USB driver for the board. Building and simulating work without it.
example: LDR-010: cannot load ftd2xx.dll: the specified module could not be found
see: LDR-002
hint: ftd2xx.dll not found: plug the board in and wait for Windows Update, or install FTDI's D2XX driver from https://ftdichip.com/drivers/d2xx-drivers/

## PIN-001 pin-unassigned
title: A port has no pin
what: The top-level design has an input or output bit that is not assigned to a pin of the board.
why: A port was added to the design but the pin table does not have a pin for it, or the constraints file does not mention it.
fix: Open Pin Assignment, choose a board resource (a switch, LED, button or connector pin) for the bit, and write the constraints again.
example: port bit `led[3]` has no pin
see: PIN-002

## PIN-002 pin-duplicate
title: Two ports use the same pin
what: The same physical pin is assigned to two different port bits.
why: Two ports were given one board resource by accident, often after copying lines in the constraints file.
fix: Give one of the ports a different pin. The message lists the bits that share the pin.
example: pin H17 is used by `led[0]` and `led[1]`
see: PIN-001

## PIN-003 pin-direction
title: A pin does not match the port direction
what: An input port is assigned to a pin that can only be an output (for example an LED), or the reverse (an output to a button).
why: The board resources have fixed directions. A button or switch can only be read, an LED can only be driven.
fix: Choose a resource of the right kind for the port, or change the port's direction in the design.
example: `sw[0]` is an input but LD0 (H17) is an output-only resource
see: PIN-001

## PIN-004 pin-not-on-board
title: The pin is not one the board lists
what: The constraints file uses a pin name that does not exist on the selected board.
why: The file was written for another board, or the pin name is misspelt.
fix: Check the pin against the board's pin table in Pin Assignment, or choose the right board in the project.
see: PIN-005

## PIN-005 port-unknown
title: The constraints file names a port the design does not have
what: A line in the constraints file refers to a port that is not in the top module.
why: The port was renamed or removed in the design, or the file belongs to another design.
fix: Rename the port in the constraints to match the design, or delete the unused line.
see: PIN-004, PIN-006

## PIN-006 port-range-offset
title: A port's bit numbers do not start at 0
what: A port of the top module is declared with a range such as `[4:1]` or `[0:3]` instead of `[3:0]`.
why: The constraints file names each bit by the number the design declares: for `output [4:1] ja` the bits are `ja[1]` to `ja[4]`, and `ja[0]` does not exist. Mixing the two numberings leaves bits without pins.
fix: Nothing, if the constraints file uses the declared numbers. Otherwise declare the port as `[3:0]` and number the constraints from 0.
example: port `JA` is declared [4:1]: the constraints file must name its bits JA[1] .. JA[4] (most designs use [3:0])
see: PIN-005

## PIN-007 pin-file-line
title: A line of the pin file cannot be read
what: The pin file (.cst) of the Tang Nano has a line that the tools would skip without stopping.
why: The `;` at the end or the quotes around the port name are missing, two statements are on one line, or the line comes from the pin file of another board (an .xdc file).
fix: Write one statement per line, as in the example. The Pin Assignment pane can write the whole file for you.
example: IO_LOC "led[0]" 10;
  IO_PORT "led[0]" IO_TYPE=LVCMOS18 PULL_MODE=UP DRIVE=8;
see: PIN-008, PIN-004
hint: One statement per line, the port name in quotes, a `;` at the end.

## PIN-008 pin-setting
title: A setting of a pin has a value that does not exist
what: IO_TYPE, PULL_MODE or DRIVE in the pin file (.cst) has a value the chip does not know.
why: The value is misspelt, or it was copied from the file of another chip.
fix: Use one of the values the message lists.
example: `led[0]`: IO_TYPE=LVCMOS99 is not known; use LVCMOS33, LVTTL33, LVCMOS25, LVCMOS18, LVCMOS15, LVCMOS12
see: PIN-007, PIN-009

## PIN-009 pin-voltage
title: The voltage of a pin does not fit the board
what: IO_TYPE in the pin file (.cst) names a voltage that the board does not supply to that pin, or pins of one bank are given two voltages.
why: The pins of the chip are in groups (banks), and each bank has one supply voltage, fixed by the board. On the Tang Nano 9K the LEDs, the buttons and the pins 79 to 86 have 1.8 V, all others have 3.3 V. On the Tang Nano 4K the pins 13 to 23, the buttons among them, have 1.8 V, the pins 27 to 35 have 2.5 V, all others 3.3 V. On the Tang Nano 20K and 1K all pins have 3.3 V.
fix: Give the pin the IO_TYPE the message names: LVCMOS18 for 1.8 V, LVCMOS25 for 2.5 V, LVCMOS33 for 3.3 V. The Pin Assignment pane writes the right one.
example: `led[0]` on pin 10 is set to LVCMOS33 (3.3 V), but the board supplies that pin with 1.8 V: use IO_TYPE=LVCMOS18
see: PIN-008, PIN-004

## PCK-001 newer-format
title: The pack is newer than this program
what: A device or board pack file was written for a newer version of SIMILERA than the one you run.
why: The pack format number is higher than this program understands.
fix: Update SIMILERA, or use a pack made for this version.

## PCK-002 hash-mismatch
title: A pack file does not match its recorded checksum
what: The size or SHA-256 checksum of a file in a pack differs from the value written in the pack's description.
why: The file was changed, damaged in a copy, or replaced by another version.
fix: Copy the original pack again. Instructors regenerating a chip database must update the recorded checksum.
see: PCK-005

## PCK-003 duplicate-id
title: Two packs have the same id
what: Two packs found at start use the same identifier, so the program cannot tell which to use.
why: A pack folder was copied twice or two versions are installed side by side.
fix: Remove one of the two folders, or give one a different id.

## PCK-004 unknown-pack
title: The pack is not installed
what: The project asks for a pack that is not among the installed ones.
why: The pack folder was removed or renamed, or the project came from a PC with other packs.
fix: Install the pack, or choose an installed pack in Project Settings.

## PCK-005 file-missing
title: A file of the pack is missing
what: A file named in the pack's description is not in the pack folder, or it lies outside the folder.
why: A copy of the pack is incomplete, or a path in the description is wrong.
fix: Restore the missing file from the original pack. Chip databases are large and are not stored with the source: copy them from the tool bundle. A chip database that the pack marks optional (the Nexys A7-50T one is not in the default bundle) is not an error when it is absent: it is listed as "optional, not installed", and only a build for that board needs it.
see: PCK-002

## PCK-006 unknown-tool
title: The pack names an unknown tool
what: A step of the pack asks for a tool that this program does not know.
why: Packs may only use the tools shipped with the program; a new tool needs a new program release.
fix: Use only the tool names listed in the tools table, or update SIMILERA.

## PCK-007 unknown-placeholder
title: The pack uses an unknown placeholder
what: A command line or script in the pack contains a name in braces, such as {run}, that is not in the list of allowed placeholders.
why: A misspelt placeholder, or one meant for a newer version.
fix: Correct the spelling using the placeholder table in the pack guide.

## PCK-008 key-missing
title: A required entry of the pack is missing or has the wrong type
what: The pack's description file lacks a required entry, or an entry has the wrong kind of value.
why: The file was edited by hand and a key was removed or written as text where a number is expected.
fix: Compare with a working pack file and restore the entry.

## PCK-009 incomplete
title: The pack has a value that is not verified
what: A field holds the words "Could not verify", meaning the information was not confirmed (for example the identification number of a chip for which no board exists).
why: The pack is marked incomplete on purpose until the value is checked.
fix: This is a warning, not an error. Features that need the value (such as the wrong-part check) are skipped or ask for confirmation.

## PCK-010 no-flow
title: The pack has no build flow
what: A pack that describes only a board or part list, without synthesis and place-and-route steps, was selected for a build.
why: Some packs are for information or for programming only.
fix: Choose a device pack that includes a flow for building.

## PCK-011 no-pin-licence
title: Pin data without a recorded licence
what: A board pack includes pin data but does not record under which licence that data may be used.
why: The pack rules require the source and licence of pin data, so that redistribution is lawful.
fix: Add the source and licence of the pin data to the pack's description.

## PCK-012 revision-range
title: The pack revision does not fit the board
what: The board pack accepts only certain revisions of the device pack, and the installed one is outside that range.
why: A device pack was updated or the board pack is older.
fix: Install matching versions of the two packs.

## PCK-013 pin-twice
title: A pack lists one pin twice
what: Two resources in a board pack use the same pin.
why: A typing error in the pin table or a copied row.
fix: Correct the pin table of the board pack.
see: PIN-002

## PCK-014 part-mismatch
title: The board's part is not in the device pack
what: A board pack names a part that the device pack it points to does not list.
why: The board pack and device pack do not belong together.
fix: Use the device pack that lists the board's part, or correct the part name.

## PCK-015 ambiguous-pack
title: Several packs list the part
what: Two installed packs list the project's part and the project does not say which to use.
why: The project file has no pack entry.
fix: Add the pack name to the project, or remove the extra pack.

## PCK-016 pack-part
title: The project's pack does not list its part
what: The project names a pack but that pack does not include the project's part.
why: The part or the pack name in the project is wrong.
fix: Correct either the part or the pack name in Project Settings.

## PCK-017 kind-mismatch
title: The pack kind and file name disagree
what: A file says it is a device pack but is named like a board pack, or the reverse.
why: A file was renamed or copied from the wrong place.
fix: Rename the file or correct its kind entry.

## PCK-018 idcode-parse
title: A chip identification number is not valid
what: An identification (IDCODE) entry is neither a 32-bit hexadecimal number nor the "Could not verify" marker.
why: A typing mistake, or a shorter or decimal value.
fix: Write the number as 8 hexadecimal digits, for example 0x03631093, or use the marker if it is not known.

## PCK-019 clock-missing
title: The board's clock resource does not exist
what: The board pack names a clock input that is not among its resources.
why: A name was misspelt or the row was removed.
fix: Add the clock pin to the resources or correct its name.

## PCK-020 svg-refused
title: The board drawing is not allowed
what: A board drawing contains something the program does not accept in a drawing, such as a script or a link to another file.
why: Drawings are only allowed to use plain shapes and text, so that opening one can never run code.
fix: Remove scripts, external links and unusual elements from the drawing.

## PCK-021 xdc-disagree
title: The constraints file disagrees with the pin table
what: The board's default constraints file gives a pin different from the pin table of the board pack.
why: One of the two was edited without the other.
fix: Regenerate the default constraints file from the pin table or correct the table.
see: PIN-002

## PCK-022 template-line
title: A script line is not allowed
what: A line in a pack's synthesis script template was refused by the guard that allows only known commands.
why: The template uses a command or an output path that is outside the allowed set.
fix: Use only the commands listed in the pack guide.

## PCK-023 dialect
title: The constraints dialects differ
what: The board pack and the device pack use different forms of the constraints file.
why: They were made for different tool versions.
fix: Use packs made for the same constraints form.

## PCK-024 part-binding
title: A board part does not fit the board
what: The board pack lists a part for the board simulation (a sensor, the VGA connector, the serial line) whose lines do not fit: a role the model does not have, a required role missing, a resource the board does not have, a list of the wrong length, or two parts that both drive one line.
why: The parts list of the board pack was written by hand and has a mistake.
fix: Correct the `parts` list in the board pack's board.json: each role names resources of the pack, and a line that one part drives belongs to that part alone (parts that only watch a line may share it).

## PCK-025 unknown-part-model
title: A board part's model is not known
what: The board pack lists a part whose model kind this version of the program does not have, so the board simulation leaves that part out.
why: The pack was made for a newer version of the program, or the model name is misspelt.
fix: Check the model name in the pack's `parts` list, or use a version of the program that has the model.
## FLW-000 status
title: Progress line
what: A message from the program itself: a step started or finished, or a project event.
why: The program reports what it is doing so that you can follow the flow.
fix: Nothing to fix.

## APP-001 crash-last-run
title: SIMILERA closed unexpectedly last time
what: The last time SIMILERA ran it stopped because of an internal error (a fault in SIMILERA, not in your design), or its window could not be opened. The message shows what it recorded; the record is kept as a crash-<time>.txt file in SIMILERA's settings folder.
why: A bug in SIMILERA, or (when the window could not be opened) a graphics driver that does not offer OpenGL 2.0.
fix: Save your work often and carry on. If it happens again, send the crash file and the steps that led to it to the contact on the project page (Help > About). For a window that cannot be opened, update the graphics driver.
hint: send the crash file from the settings folder if it happens again

## FLW-001 tool-missing
title: A tool was not found
what: The program looked for a tool (for example Yosys or nextpnr) at the expected path and it is not there.
why: The tool folder is not set, the bundle was not unpacked completely, or an antivirus program removed a file.
fix: Open Settings, Tools and paths, and set the folder of the tool bundle. Check that the files named in the message exist. On a lab PC unpack the whole bundle again.

## FLW-003 tool-could-not-start
title: A tool could not start, or Windows ended it
what: SIMILERA started one of its tools (for example Yosys, nextpnr or the simulator) and Windows stopped it at once or during the run. The message names the reason and the Windows code, such as 0xC0000135 (a DLL it needs was not found).
why: Usually the tool bundle is incomplete or damaged (a file was removed by an antivirus program, or the copy was interrupted), or a DLL of the same name from another program was loaded. A crash code (0xC0000005) can also come from a fault in the tool itself.
fix: Run Check Environment. If it reports a problem with the tools, reinstall SIMILERA. If the step crashes again with the same design, keep the run folder and report it.
example: yosys could not start: a DLL it needs was not found (Windows code 0xC0000135); the tool bundle may be incomplete. Run Check Environment, or reinstall SIMILERA.
hint: run Check Environment; reinstall SIMILERA if a tool file is missing

## FLW-004 tool-not-in-browser
title: This tool does not run in the web version
what: SIMILERA Web runs in a web browser, which can only run the simulator (Icarus Verilog: iverilog and vvp). The step asked for another tool, such as Yosys, nextpnr, the bitstream writer, Verilator or the board programmer, and it was not started.
why: Synthesis, implementation, bitstream generation, Verilator and board programming need the desktop tool bundle, which the web version does not include yet.
fix: Use Run Simulation in the web version. For synthesis, implementation, the bitstream and loading the board, open the project in the desktop SIMILERA.
example: yosys: not available in the browser (SIMILERA Web runs only the simulator, Icarus Verilog); use the desktop SIMILERA for this step
hint: use the desktop SIMILERA for this step
## FLW-002 cmd-metachar
title: A step script was not generated
what: The script that "Run in terminal" would run was not written because a path or argument contains a double quote or a line break.
why: Such characters cannot be quoted safely in a Windows command file. The program itself was started without a shell and is not affected.
fix: Rename the folder or file so that it has no double quote or line break, then open the script again.

## GEN-001 tool-line
title: A warning or error from a tool
what: A tool printed a warning or an error line that this program has no special explanation for. The text is the tool's own line.
why: The message is real but uncommon, or comes from a tool version this program has not seen.
fix: Read the text, find the line in the Build Log (double-click the message) and read the lines around it. If you find a message that keeps coming back, tell the course staff: it can get its own explanation.

## SIM-001 tb-hierarchical
title: The testbench looks inside the design, and the netlist has no inside
what: The post-synthesis simulation runs your testbench against the mapped netlist, which is the design after synthesis turned it into hardware primitives. The testbench refers to a signal inside the design by its full dotted name (for example dut.u_ram.mem), and no such name exists in the netlist.
why: Synthesis flattens the design: the modules disappear and their internal wires get new names. A testbench that reaches into the RTL with a hierarchical name works for the RTL simulation only. Names of the design's own ports still work.
fix: Use a testbench that checks the ports only. Copy the testbench, delete or rewrite the checks that read internal signals (check the outputs instead), and name the copy for the netlist run, for example tb_name_ports.sv. Then set netlist_tb=<file> in similera.proj, or let the project use the _ports file automatically.
example: // works on RTL only
  check(dut.u_ram.mem[1] === 8'd9);
  // works on both: compare an output port
  check(out_reg === 8'd9);
see: SIM-002, ICV-001
hint: The netlist has no internal names: check the design's ports only, or use the _ports testbench.

## SIM-002 netlist-mismatch
title: The RTL and the netlist behave differently
what: At a clock edge, a compared output had a different value in the RTL simulation and in the simulation of the synthesised netlist. The message gives the signal, the time, and both values.
why: Typical causes are a signal that was never reset or initialised (the RTL starts at 0 or x by chance, the netlist differently), code that behaves differently in simulation than in hardware (for example a blocking assignment in clocked logic or a race between two always blocks), a latch, or a mistake in the synthesis tool. The first difference is the most useful one: everything after it may be a consequence.
fix: Look at the signal and the time in the waveform viewer, then find which signal feeds it. Add a reset or an initial value, remove the race, and run again. If the RTL itself is wrong, fix it first.
see: SIM-003, YOS-002
hint: RTL and netlist differ at this clock edge: check resets, initial values and races around this signal.

## SIM-003 signal-absent
title: A signal to compare is missing from a waveform file
what: The comparison needs the same signals in the RTL waveform and in the netlist waveform. One of them is missing in one file, so nothing was compared.
why: The testbench did not dump the signal, the name differs between the two runs, or a simulation stopped early and wrote no values. A missing signal is an error because skipping it would hide a difference.
fix: Check that the testbench dumps the design's ports (a $dumpvars call at the top of the testbench) and that the signal name is spelled the same in both runs. If you gave a list with --signals, check it for typing mistakes.
see: SIM-002

## SIM-004 vcd-too-large
title: The waveform file became too large
what: The simulation wrote more waveform data than the size limit allows, so it was stopped. The limit protects your disk and the time to load the waveform.
why: The netlist has far more signals than the RTL (every gate and flip-flop is dumped), so its waveform file is many times larger. A long testbench or a fast clock makes it larger still.
fix: Shorten the testbench, dump fewer signals (for example only the top-level ports), or raise the limit with the project key netlist_vcd_cap_mb or the option --vcd-cap-mb.
see: SIM-002

<!-- Lint (GS-4): findings of the check before synthesis (similera-cli lint, Flow > Lint). Texts are own words. -->

## LNT-000 not-checked
title: Lint finished (and what it cannot check)
what: The lint step has run. This row lists the checks that were not made because no tool in the bundle can report them. Do not read the absence of those findings as "the design is fine in that respect".
why: Lint here is built from the diagnostics of the tools we ship: the SystemVerilog reader (slang), Yosys's proc and check passes, and one scan of the source files. A blocking assignment (=) inside an always_ff block and signals that are declared but never used are not reported by any of them, so the lint panel does not pretend to check them.
fix: Check these two by eye: inside always_ff @(posedge clk) use non-blocking assignments (<=), and delete or use signals that nothing reads.
example: always_ff @(posedge clk) q <= d;   // non-blocking, as it should be
  always_ff @(posedge clk) q = d;    // blocking: lint does NOT report this
see: LNT-001, LNT-005

## LNT-001 logic-loop
title: A signal depends on its own value
what: In your combinational logic a signal is computed from itself without a register in between. Most often an always_comb (or always @*) block does not give the signal a value on every path, for example an if without an else.
why: Hardware cannot leave a wire undefined. When a branch does not assign the signal, the tool keeps the old value, which closes a loop from the output back to its own input. In an always_ff block this does not happen: a register is meant to remember.
fix: Assign the signal on every path: put a default value at the top of the always_comb block, add the missing else or default branch, or, if you do want memory, use a clocked always_ff register.
example: always_comb begin
    q = 1'b0;          // default value first
    if (sel) q = a;
  end
see: LNT-004, LNT-005, YOS-003
hint: The signal keeps its old value on some path. Add a default value at the top of the block, or an else.

## LNT-002 multi-driver
title: A signal is driven from more than one place
what: Two statements both set the same signal, for example two assign lines for the same name, or an assign and an always block. The tool cannot decide which one wins.
why: A wire inside the FPGA has exactly one source. Several drivers are only legal on tri-state pins at the chip boundary. In a design it is almost always a copy-and-paste mistake or two blocks that were meant to drive different signals.
fix: Keep one driver. If the value depends on a condition, choose it in one place with a conditional expression or a case. The row names the lines that assign the signal; the search that finds them looks at the start of each line only, so an assignment in the middle of a line may not be listed.
example: assign q = a;
  assign q = b;      // second driver: conflict
see: YOS-004, LNT-001
hint: A signal has more than one driver. Keep one, and choose between values in a single place.

## LNT-003 width-expand
title: A narrower value is widened silently
what: A value with fewer bits is assigned to a signal with more bits, so the missing high bits become zeros without any visible sign in the code.
why: It is easy to lose a bit or to compare the wrong ranges when the widths differ, and the code still compiles. Sometimes the widening is intended, but then it should be written out.
fix: Make the widths agree: declare the signal as wide as you mean, or write the padding yourself with a concatenation such as {4'b0, w4}.
example: logic [7:0] wide;  assign wide = w4;   // w4 is 4 bits
  assign wide = {4'b0, w4};              // explicit
see: YOS-005
hint: The widths differ. Declare the signal with the width you mean, or write the padding with {n'b0, x}.

## LNT-004 case-default
title: A case statement has no default
what: A case statement does not say what happens for the values none of its branches name.
why: In combinational logic a missing default means the output keeps its old value for those inputs, which makes a loop or a latch. In clocked logic it is harmless today and a surprise when a new value is added later.
fix: Add a default branch that gives every output a safe value.
example: case (s)
    2'd0: cs = 2'd1;
    2'd1: cs = 2'd2;
    default: cs = 2'd0;
  endcase
see: LNT-001, YOS-006
hint: Add a default branch that assigns every output, so no input value is left undefined.

## LNT-005 latch-inferred
title: A latch was created in a Verilog file
what: A Verilog always @* block does not assign a signal on every path, so the tool built a latch (a level-sensitive memory element) to hold the old value.
why: The same cause as LNT-001, seen through the plain Verilog reader: an if without an else, or a case without a default, inside combinational logic. Latches are rarely wanted by beginners and make timing hard to follow.
fix: Assign the signal on every path (a default value at the top, an else, a default case), or use a clocked always @(posedge clk) register if you want memory.
example: always @* begin
    q = 1'b0;
    if (sel) q = a;
  end
see: LNT-001, YOS-002
hint: A signal is not assigned on every path of the combinational block. Add a default value or an else.

## LNT-006 delay-ignored
title: A # delay in a design .v file is ignored
what: A time delay such as #5 sits in a design file with the .v ending. The simulator waits for it, but when the design is built for the FPGA the Verilog reader drops it without any message, so the hardware has no delay at all.
why: A # delay only moves simulated time. Hardware runs on a clock, and real gates have their own delays that you cannot write in code. In a .sv file the same line stops synthesis with an error (YOS-007); in a .v file it passes silently, so simulation and hardware can quietly disagree. This finding comes from a scan of the source text: code switched off by an ifdef is still scanned, and a delay on a gate primitive is not found.
fix: Remove the delay from the design and express the timing with the clock: a counter that counts N cycles and then raises an enable, or a small state machine. Keep # only in testbench files such as tb_*.v.
example: assign #5 y = a & r;                 // ignored when built
  always @(posedge clk) y <= a & r;      // the clocked way
see: YOS-007, LNT-000
hint: The # delay only works in simulation; the built design has none. Use a clock, counter or enable instead.

## LNT-007 slang-warning
title: A warning of the SystemVerilog reader
what: The SystemVerilog reader (slang) printed a warning that is not one of the specific rules above. The category is in square brackets at the end of the line, for example [-Wsign-compare].
why: slang checks the code more strictly than the simulator does. Typical categories are mixing signed and unsigned values in a comparison, unused values and implicit conversions. They are not errors, but they often point at a real mistake.
fix: Read the warning text and the category, open the line it names, and decide whether the code does what you meant. A signed against an unsigned comparison is fixed by making both sides the same kind, for example with a cast.
example: counter < 20'sd5      // signed constant against an unsigned counter
  counter < 20'd5             // both unsigned
see: LNT-003

## LNT-008 clock-unconstrained
title: A clock input has no clock constraint
what: An input of the top module clocks flip-flops, but the constraint file has no create_clock line for it. (A project without a constraint file is not checked: it cannot be built for the board anyway.)
why: create_clock tells the build how fast the clock is. Without it the tools do not know how much time the logic between two flip-flops may take, so the timing report cannot warn you when the design is too slow for the board's clock.
fix: Add one create_clock line per clock input to the .xdc file, with the period in nanoseconds. The Nexys A7 board clock is 100 MHz, a period of 10 ns.
example: create_clock -period 10.000 [get_ports clk]
see: LNT-009
hint: Add create_clock -period <ns> [get_ports <clock>] to the .xdc file.

## LNT-009 clock-from-logic
title: Flip-flops are clocked by a clock made by logic
what: Some flip-flops do not use the clock input as their clock but a signal made inside the design: the output of a flip-flop (a divided clock, such as a slow clock from a counter) or of a gate (a gated clock, such as clk & enable).
why: Such a clock reaches its flip-flops later than the real clock and is not on the FPGA's clock network, so its timing is not checked. A gated clock can also glitch when the enable changes. The design may simulate correctly and still fail, or fail now and then, on the board. The location is where the clock is made; the text names where it is used.
fix: Clock every flip-flop with the board clock. Turn the slow signal into a one-cycle pulse (an enable or tick) and write if (tick) ... inside the clocked block.
example: always @(posedge slow_clk) led <= led + 1;          // divided clock
  always @(posedge clk) if (tick) led <= led + 1;       // one clock, an enable
see: LNT-008
hint: Use the board clock everywhere and this signal as an enable: always @(posedge clk) if (tick) ...

## LNT-010 input-unsynchronised
title: An input is used without a synchroniser
what: An input of the top module (a button, a switch, a serial line) reaches clocked logic directly, through gates, or through only one flip-flop. Clock inputs and reset pins are not checked.
why: An outside signal can change at any moment, also just at a clock edge. A flip-flop that samples it then may take a while to settle (metastability), and two flip-flops that read the same input can see different values in the same cycle. Two flip-flops in a row give the first one a whole clock cycle to settle. The check cannot tell an input that a device sends in step with a clock your own design makes (microphone or SPI data sampled on that clock's edge): there one flip-flop can be enough, and the finding can be left as it is.
fix: Pass every outside input through two flip-flops clocked by the same clock, and use only the second one in the rest of the design. A button usually needs a debouncer after the synchroniser too.
example: always @(posedge clk) begin btn_s1 <= btnc; btn_s2 <= btn_s1; end
  always @(posedge clk) if (btn_s2) count <= count + 1;
see: LNT-009
hint: Pass the input through two flip-flops in a row (s1 <= in; s2 <= s1;) and use only s2.

## PRJ-001 name-invalid
title: The project name is not allowed
what: The name you typed cannot be used as a project name. A project name is also the name of its folder, so it follows the rules for Windows file names.
why: Windows does not allow some characters and names in a file name (a backslash, a colon, a question mark, CON, NUL and similar). The characters & % ^ ! are refused too because the command window treats them specially and a name with them would break the scripts that run the tools.
fix: Use letters (also non-English ones), digits, spaces, the underscore, the hyphen and the dot. Do not start the name with a hyphen or a dot, and do not end it with a dot or a space. Keep it under 64 characters.
see: PRJ-002
hint: Use letters, digits, spaces, _ and -; no & % ^ ! or \ / : * ? " < > |.

## PRJ-002 destination-not-empty
title: The folder already holds files or a project
what: The folder the new project would be written to exists and is not empty, or it already contains a project file.
why: Writing into a folder that already has files could overwrite your work, so the program refuses and writes nothing.
fix: Choose another name or another location, or empty the folder first. To work on the project that is already there, use Open Project instead.
see: PRJ-001
hint: Pick another name or location; nothing was written.

## PRJ-003 write-failed
title: A project file could not be written
what: The program tried to create the project folder or one of its files and the system refused (no permission, a full disk, a locked folder, or a name the system rejects).
why: The location may be read-only, protected by Windows, or on a drive that is not ready. Anything written so far is removed again, so no half-made project is left behind.
fix: Choose a location you can write to, such as a folder under Documents, and try again.
see: PRJ-002
hint: Nothing is left behind; choose a folder you can write to.

## PRJ-004 unknown-choice
title: Unknown board, example or template
what: The board, example or template named in the request is not one this program ships (or one found in the templates folders).
why: A name was mistyped on the command line, or a template file was removed or renamed. A snippet or a testbench template also cannot be the starting point of a whole project.
fix: Use the lists in the New Project wizard, or run similera-cli new without options to see the usage. Boards are nexys_a7_100 and nexys_a7_50; examples are led4 and mini-cpu.
see: TPL-001
hint: Choose a board, example or template from the lists.

## PRJ-005 source-refused
title: A source file was refused
what: A file you asked to add to the new project cannot be used: its type is not one of .v, .sv, .vh, .svh or .xdc, the name is listed twice, or it could not be read.
why: The flow reads only these file types, and two files with the same name in one folder cannot both be copied. A file that cannot be read cannot be copied.
fix: Remove the file from the list or rename it, and check that it exists and is not open exclusively in another program.
see: PRJ-003
hint: Only .v, .sv, .vh, .svh and .xdc files, each once.

## PRJ-006 no-clock-port
title: No clock port found for the board's clock
what: You asked for the board's clock constraint, but the top module has no single-bit input whose name starts with clk or clock, so no constraint was written.
why: The clock pin of the board can only be tied to a port the program can recognise as the clock. A differently named clock needs a hand-written line.
fix: Rename the clock port to clk, or add the constraint yourself in the Pin Assignment pane. The project was created without a constraint file.
see: PIN-001
hint: Name the clock port clk or assign it in the Pin Assignment pane.

## TPL-001 value-invalid
title: A template value is not valid
what: One of the values entered for a template (a module name, a width, a clock or reset name, the reset polarity) is outside what the template accepts, so nothing was inserted or created.
why: A name must be a legal SystemVerilog identifier and not a keyword; a width must be a whole number in the template's range; the clock and the reset need different names. The message names the field and the rule.
fix: Correct the field named in the message; the preview shows the result once all values are valid.
see: PRJ-004
hint: Fix the field named in the message.
## DOC-001 tool-missing
title: A program of the tool bundle was not found
what: The environment check looked for one of the programs the flow needs (Yosys, nextpnr, fpga-as, Icarus Verilog's iverilog and vvp, or openFPGALoader) and the file is not where the program expects it.
why: The bundle was unpacked only in part, a file was deleted or quarantined by an antivirus program, or the tool folder in Settings points to the wrong place. Without the program, the step that uses it cannot run (openFPGALoader is only needed for loading the board).
fix: Unpack the SIMILERA tool bundle again next to similera.exe, or open Settings > Tools and paths and set the folder or the single path. Then press Re-check. The command line takes --bundle <folder> or the SIMILERA_BUNDLE variable.
example: [Problem] yosys (DOC-001)
    not found at C:\similera\bundle\oss\bin\yosys.exe
see: DOC-002, FLW-001
hint: A program of the tool bundle is missing: unpack the bundle again or set its folder in Settings > Tools and paths.

## DOC-002 tool-not-starting
title: A program is there but does not start
what: The file exists, but starting it did not work (or it gave no answer within 5 seconds).
why: A DLL next to the program is missing, the file is blocked by Windows (a downloaded zip marks every file), an antivirus program stopped it, or the file belongs to another kind of Windows.
fix: Unpack the bundle again into a folder you own (not Program Files). If Windows or an antivirus program showed a message, allow the file. Right-click the zip, Properties, and tick Unblock before unpacking. Then press Re-check.
see: DOC-001
hint: The program exists but does not start: unpack the bundle again, and allow the files if Windows or an antivirus program asked.

## DOC-003 temp-missing
title: TEMP or TMP is not set
what: Yosys writes temporary files and crashes in its ABC step when the TEMP and TMP variables are not set. At least one of them is missing or names a folder that does not exist.
why: The check starts from the environment this program was started in. A launcher or a script can start it with a stripped environment.
fix: Nothing is needed for builds started from SIMILERA: it passes TEMP and TMP to every tool. If you run Yosys by hand, set both to a folder you can write to, for example C:\Users\<you>\AppData\Local\Temp.
see: DOC-001
hint: TEMP or TMP is not set. Builds from SIMILERA still work; set them only if you start Yosys by hand.

## DOC-004 chipdb-problem
title: The chip database is missing or damaged
what: The implementation step needs a chip database file for the part (for example chipdb-xc7a100t.bin). The file is not in data/chipdb of the bundle, or its SHA-256 differs from the value recorded for the pack, which means the copy is damaged or comes from another build.
why: The bundle was copied only in part, a big file was cut off during a download or copy, or an older bundle is mixed with a newer program.
fix: Copy the file again from the bundle (it is 30 to 40 MB). If the check still reports a different hash, ask the person who made the bundle for a new one. A database that is only optional (another board) shows as information and needs no action.
see: DOC-005, PCK-005
hint: The chip database is missing or does not match its recorded SHA-256: copy it again from the bundle.

## DOC-005 xray-missing
title: The X-Ray data of the part is missing
what: The bitstream step reads the Project X-Ray data of the part from data/prjxray-db/artix7. The folder of the part is missing there.
why: The data folder was not copied, or it was trimmed and does not hold this part.
fix: Copy data/prjxray-db back into the bundle. The default bundle holds the data of the supported boards; another part needs its data pack.
see: DOC-004
hint: The X-Ray data folder of the part is missing: copy data/prjxray-db back into the bundle.

## DOC-006 not-writable
title: A folder the program writes to does not accept files
what: A small test file could not be created in the temporary folder or in the project folder. Builds write build/ and runs/ next to your sources.
why: The project is in a protected place (Program Files, a read-only share, a folder owned by another user) or the disk is full.
fix: Move the project into a folder you own, such as Documents or a USB stick, and open it from there. Free some disk space if the disk is full.
see: PRJ-003
hint: The project folder does not accept files: move the project to a folder you own.

## DOC-007 board-state
title: The board is not ready for loading
what: The environment check asked openFPGALoader about the board (a read-only question). The answer was not "a board is ready": nothing is connected, the USB driver is wrong, another program holds the board, or the answer was not understood.
why: Common causes are a charge-only USB cable, a board that is switched off, a second program that is using the board, or the FTDI driver bound to the JTAG interface where openFPGALoader needs WinUSB.
fix: Check the cable, power switch and port first. If a board is listed on USB but cannot be opened, follow the driver step: Zadig, Options > List All Devices, the board's first interface, driver WinUSB, Replace Driver. SIMILERA never changes a driver by itself. A board is only needed to load; building and simulating work without it.
see: OFL-001, OFL-002, OFL-003
hint: The board is not ready: check the cable and power, then the WinUSB driver step.

## DOC-008 path-non-ascii
title: A folder name holds non-ASCII letters
what: A folder name of the project or of the tool bundle holds letters outside plain English letters (for example an accent or a non-Latin letter).
why: Yosys cannot open its log file below such a folder. For projects SIMILERA works around this with a folder link made only from plain letters; for the tool bundle itself this was not tested.
fix: Keep the tool bundle in a folder with a plain name. For a project, nothing is needed if the check says that the junction works; otherwise move it to a folder with a plain name (spaces, & and % are fine).
see: DOC-006
hint: A folder name holds non-ASCII letters: use a plain English name for the tool bundle.

## FNT-001 font-fallback
title: The chosen editor font could not be loaded
what: The editor font you chose in Settings (an installed font or a font file) is missing, cannot be read, or failed to load, so SIMILERA is using its built-in monospace font instead. Nothing is lost: your text and your choice of size are unchanged.
why: The font file was moved or deleted, it is on a drive that is not connected, the file is damaged, or it is not a font that this program can read.
fix: Open Settings > Editor and pick another font, or pick Custom file and choose the file again. Reset to default puts back the default font and size.
example: custom font file C:\Fonts\MyMono.ttf could not be read
see: FNT-002
hint: The chosen editor font could not be loaded: the built-in monospace font is used (Settings > Editor).

## FNT-002 font-refused
title: A custom font file was refused
what: The file you picked as the editor font was not accepted, so the font you were using before stays in place.
why: The file is not a font that can be read (for example a text file renamed to .ttf), it is larger than 20 MiB, or it has no character map for plain letters and digits, so code could not be drawn with it.
fix: Pick a different .ttf or .otf file. Fixed-width (monospace) fonts line up code best. Fonts that come with Windows are listed in the family chooser without a file dialog.
example: not a font file: notes.ttf
see: FNT-001
hint: The font file was refused: choose a .ttf or .otf file with a character map (at most 20 MiB).

## RUN-001 diff-too-large
title: A step log is too large to compare
what: The two runs you are comparing have a step log with more than 300,000 lines on one side, so that step was skipped and the other steps were compared normally.
why: A line-by-line comparison has to hold both logs in memory and look for the smallest set of changes. The limit keeps the program quick and keeps the memory use small. No part of a log is cut silently: the step says that it was skipped.
fix: Compare the steps that were compared, open the two logs in the Build Log and search them, or run both again at the Normal verbosity level (Settings > Flow), which writes much shorter logs than Verbose or Debug.
example: 412000 lines in run A and 14319 in run B: over the limit of 300000 lines per step (RUN-001)
see: RUN-002
hint: A step log has more than 300,000 lines: that step was not compared. Use the Build Log search or the Normal verbosity level.

## RUN-002 run-not-found
title: There is no run with this id
what: The run you asked for is not in the runs folder of the project, so nothing was compared, marked or deleted.
why: The run was deleted (the program keeps the newest 20 runs and removes older ones that are not marked Keep), the id was typed wrongly, or you are in another project folder. A run id is the date and time the run started, for example 20261204-101502.
fix: List the runs of the project (Consoles > Runs, or similera-cli runs list) and use an id from the list. Mark a run as Keep to stop the program from deleting it when it makes room for new runs.
example: similera-cli runs diff 20261204-101502 20261204-101733 --project C:\labs\counter
see: RUN-003, RUN-001
hint: No such run in this project's runs folder: see the list in Consoles > Runs.

## RUN-003 keep-protected
title: A run marked Keep is not deleted
what: You asked to delete a run that is marked Keep, so it was left as it is.
why: Keep is a protection: it stops both the delete button and the automatic clean-up (which keeps the newest 20 runs) from removing a run that you want to compare against later.
fix: Switch Keep off for that run (the Keep button in Consoles > Runs, or similera-cli runs keep <run> --off) and delete it afterwards.
see: RUN-002
hint: This run is marked Keep: switch Keep off before deleting it.

## CLK-001 several-clocks
title: The constraints file defines more than one clock
what: The Clock field can only change the period of a project that has a single clock. This constraints file has several create_clock lines, and the program cannot tell which one you mean, so it changed nothing and lists them.
why: Guessing the clock could silently change the wrong timing target. With two clocks (for example a board clock and a generated one) the right one depends on your design.
fix: Edit the create_clock line you want in the constraints file by hand, or remove the clocks you do not need. A design that has one clock port and one create_clock line works with the field.
example: create_clock -period 10.000 [get_ports clk]
  create_clock -period 20.000 [get_ports clk_slow]
see: CLK-002, CLK-003
hint: The constraints file has several clocks: the Clock field does not guess; edit the create_clock line by hand.

## CLK-002 value-invalid
title: The clock period or frequency is not usable
what: The value in the Clock field is not a number, or it is outside the range the program accepts: a period from 1 ns to 10,000 ns, which is a frequency from 100 kHz to 1,000 MHz.
why: The place-and-route tool takes the target from the create_clock line. A zero, a negative number or a value that is far out of range would give a constraint the tool cannot use or a result that means nothing.
fix: Type a period in nanoseconds (10 means 100 MHz) or a frequency in megahertz (100 means a 10 ns period) and pick the matching unit. A Nexys A7 clock input runs at 100 MHz, a 10 ns period.
example: 10 ns = 100 MHz,  5 ns = 200 MHz
see: CLK-001, CLK-003
hint: Use a period of 1 to 10,000 ns (or 0.1 to 1,000 MHz).

## CLK-003 no-clock-found
title: There is no clock line to change
what: The constraints file has no create_clock line, and the program does not know which port is the clock, so it cannot add one.
why: The Clock field changes an existing create_clock line, or adds one for the clock port of the board. The project has no board clock (or no constraints file), so there is nothing to attach the line to.
fix: Add a create_clock line for your clock port to the constraints file, for example create_clock -period 10.000 [get_ports clk], or create the project from a board so the clock port is known. The field works on that line afterwards.
example: create_clock -period 10.000 -name sys_clk [get_ports clk]
see: CLK-001, CLK-002
hint: No create_clock line and no known clock port: add one to the constraints file first.

## DAT-001 index-invalid
title: The list of known data packs cannot be used
what: The file datapacks.index.json, which lists the data packs that SIMILERA knows by their SHA-256, is missing, is for a newer version of the program, or is damaged.
why: The file is part of the program. A copy of the program may be incomplete, or the file was edited.
fix: Reinstall or update SIMILERA. Until then every imported pack counts as unverified (you can still install one after you confirm that you trust it) and the data that is already installed keeps working.
see: DAT-009
hint: The index of known packs is unusable: packs show as unverified until you update SIMILERA.

## DAT-002 archive-unreadable
title: The pack file cannot be read as a zip
what: The file is not a zip archive, is cut short, uses encryption, the Zip64 format, several disks or a compression method other than stored or deflate, or its headers disagree with each other.
why: The download or copy was interrupted, the pack was made with a tool or an option that SIMILERA does not read, or the file was changed.
fix: Get the pack again. If you build packs yourself, use similera-cli data build, which writes a plain zip. Do not set a password and do not use Zip64.
see: DAT-003, DAT-013
hint: Not a plain zip (or damaged): copy the pack again, or rebuild it with similera-cli data build.

## DAT-003 file-hash-mismatch
title: A file of the pack is not what datapack.json says
what: The SHA-256 or the size of a file differs from the value written in datapack.json, or the CRC of a zip entry is wrong. Nothing was installed.
why: The pack was damaged on the way, or its files were changed after datapack.json was written. SIMILERA never installs data that fails this test, whatever you answer.
fix: Get the pack again from the person who made it. If you made it, rebuild it with similera-cli data build.
see: DAT-002, DAT-013
hint: A file does not match its recorded SHA-256: the pack is damaged or was changed. Nothing was installed.

## DAT-004 path-rejected
title: A path inside the pack is not allowed
what: A file name in the pack is absolute, has .., a drive letter or a colon, is a reserved Windows name (such as CON or NUL), appears twice, or the entry is a link or a reparse point.
why: Such names can make an archive write outside the folder it should write into. SIMILERA refuses them before it reads anything.
fix: Rebuild the pack with similera-cli data build, which only writes plain relative paths. Never put links or junctions in a pack folder.
see: DAT-012
hint: A path in the pack points outside the pack or is a link: refused before anything was written.

## DAT-005 part-data-missing
title: The data for this part is not installed
what: The project's FPGA part needs X-Ray data (a fabric folder and a package folder) and a chip database that are not in the data folder.
why: Only the default part, the Nexys A7-100T, is installed with the program. Other parts come as data packs.
fix: Import the data pack for the part: Settings > Device data > Import, or similera-cli data import <pack>. Then build again.
see: DAT-009
hint: Part data is not installed: Settings > Device data > Import.

## DAT-006 size-exceeded
title: The pack is bigger than the limits allow
what: A file, the whole pack or the number of files is over the limits (256 MiB per file, 512 MiB in all, 2,000 files), a file compresses by more than 200 to 1, or a zip entry holds more data than its header says.
why: The limits stop a zip bomb, a small file that expands to fill the disk. SIMILERA stops while it reads, before it has written the excess.
fix: A real data pack never reaches these limits. Get the pack again; if you made it, check what you put into it.
hint: The pack is over the size limits or holds more data than declared (zip bomb guard).

## DAT-007 cancelled
title: The import was cancelled
what: You cancelled the import, or declined the confirmation. The temporary folder was removed and nothing was installed.
why: Cancel and Esc stop the import at any time.
fix: Nothing to fix. Import the pack again when you want it.
hint: Import cancelled: nothing was installed.

## DAT-008 write-failed
title: The data folder cannot be written
what: SIMILERA could not write into its data folder, or the pack's folder or file already exists with other content (default data or another pack). Nothing was changed.
why: The disk is full, you have no permission to write into the program folder, or something else holds the same name.
fix: Free space or run SIMILERA from a folder you can write to. If a name already exists, remove the other pack first (Settings > Device data > Remove).
see: DAT-010, DAT-011
hint: Cannot write into the data folder, or the target exists with other content: nothing was changed.

## DAT-009 unverified-pack
title: This pack is not on the list of known packs
what: The pack's SHA-256 is not in the list that comes with SIMILERA. It may be perfectly good, but nobody who made SIMILERA has checked it.
why: Packs made by your instructor or by someone else are not in the list. The list is how SIMILERA knows a pack is the one it expects.
fix: Install it only if you got it from someone you trust. In the program, read the dialog and click I trust this pack. On the command line, run the import again with --trust and the first 12 digits of the SHA-256 that the first run printed.
see: DAT-001, DAT-003
hint: Unverified third-party data: confirm that you trust it (--trust <12 digits> on the command line).

## DAT-010 already-installed
title: The pack is installed already
what: A pack with this id and exactly this content is installed. There is nothing to do.
why: You imported the same pack twice.
fix: Nothing to fix.
see: DAT-008
hint: Already installed with the same content: nothing to do.

## DAT-011 pack-in-use
title: A build is using the data
what: A build is running, so SIMILERA does not remove or change data packs now.
why: Removing data in the middle of a build would break the build.
fix: Wait for the build to finish (or stop it), then try again.
see: DAT-008
hint: A build is running: wait for it to finish, then try again.

## DAT-012 file-not-allowed
title: A file in the pack is not allowed
what: The pack holds a file that is not on the list of what a data pack may contain: X-Ray data of the fabric and the package folders, the chip database, datapack.json and notices. Programs, scripts, shortcuts and libraries are never allowed.
why: A data pack is data. Refusing every other name keeps a pack from carrying anything that could run.
fix: Remove the file from the pack, or get a correct pack. Packs made with similera-cli data build only hold allowed files.
see: DAT-004, DAT-013
hint: A file is not on the allowlist of a data pack (programs, scripts and other files are refused).

## DAT-013 pack-manifest-invalid
title: datapack.json is missing or wrong
what: The pack has no datapack.json, it is for a newer version of SIMILERA, it is malformed, it lists a file that is not in the pack, or the pack holds a file that it does not list.
why: datapack.json is the pack's table of contents. SIMILERA compares every file with it.
fix: Rebuild the pack with similera-cli data build, which writes a correct datapack.json. If the message says the pack is newer, update SIMILERA.
see: DAT-003, DAT-012
hint: datapack.json is missing, malformed, newer than this program, or does not match the files.

## SCH-001 unconnected
title: A part output or an input port is connected to nothing
what: An output pin of a part in your schematic, or an input port, has no wire to any other pin, port or label.
why: Logic whose result goes nowhere does nothing, and an input port that reaches nothing is not used. It is often a wire that stops one grid point short of a pin.
fix: Draw the missing wire, or delete the part or port if you do not need it. A wire connects only where its end or corner sits exactly on the pin.
see: SCH-003
hint: Draw the missing wire or delete the unused part; a wire end must sit exactly on the pin.

## SCH-002 multi-driver
title: A net has more than one driver
what: Two or more outputs (part outputs, input ports, VCC or GND) are wired to the same net, or two of them drive the same bit of a bus.
why: In hardware two outputs on one wire fight: when one drives 1 and the other drives 0 the value is undefined (X in simulation) and the real circuit may be damaged.
fix: Keep one driver per net. To choose between two signals use a 2:1 multiplexer; to combine them use a gate.
see: SCH-006, LNT-002
hint: Keep one output per net; use a multiplexer to choose between two signals.

## SCH-003 input-floating
title: An input has no driver
what: A part's input pin, or an output port of the schematic, is on a net that no output, input port or constant drives (for a bus: some bits have no driver).
why: An input that nothing drives has no defined value: the simulation shows Z or X and the hardware reads noise.
fix: Wire the input to a signal, to an input port, or to VCC or GND for a fixed 1 or 0. The enable and reset pins of the flip-flop may stay unconnected (enable then counts as 1 and reset as 0), but not on a wire that leads nowhere.
see: SCH-001
hint: Wire the input to a signal, a port, or VCC/GND for a fixed value.

## SCH-004 width-mismatch
title: Bus widths do not agree
what: A bus is wired to a one-bit pin, a tap names a bit outside its bus, or one bus has two different widths in two places.
why: Each wire carries a fixed number of bits. The gates of the library have one-bit pins, so a bus must be split into its bits with taps such as d[0].
fix: Use a label with a bit number (d[0], d[1], ...) on each one-bit wire that belongs to the bus, and give the bus one width everywhere (d[3:0] is four bits, bits 3 down to 0).
example: d[3:0]   a four-bit bus
  d[2]     bit 2 of that bus, on a one-bit wire
see: SCH-006
hint: Split a bus into bits with labels such as d[0]; give a bus one width everywhere.

## SCH-005 name-invalid
title: A name cannot be used
what: A part id, port name, label or the module name is not a legal Verilog name, is a reserved word (for example wire, logic or input), or is used twice.
why: The schematic is turned into Verilog, where these names become identifiers. Verilog names start with a letter or underscore and contain letters, digits, _ and $.
fix: Rename it, for example sum instead of 1sum or wire, and give each part and port its own name.
hint: Use letters, digits and _ (starting with a letter), avoid reserved words, and do not reuse a name.

## SCH-006 net-two-names
title: One net has two names
what: Two labels or ports with different names are on the same net, so the drawing says one wire has two names.
why: Labels connect by name. Two names on one net usually mean two nets were joined by mistake, often by a wire that crosses a pin or ends on another wire.
fix: Remove one of the labels, or separate the wires. To pass a signal straight to an output port, wiring the output port to the net is allowed: it becomes an assign.
see: SCH-002
hint: Remove one label or separate the wires that were joined by mistake.

## SCH-007 label-unattached
title: A label names nothing
what: A net label sits on no wire and no pin, so it does not name any net.
why: A label belongs to the wire it is placed on. Placed a little beside the wire, it names nothing.
fix: Move the label onto the wire (its anchor point must be on the wire or on its end), or delete it.
hint: Move the label onto the wire or delete it.

## SCH-008 file-invalid
title: The schematic file cannot be read
what: The .simsch file is not valid JSON, has no format number, was written by a newer version of SIMILERA, or has a missing or wrong field (the message names it).
why: The schematic is stored as a small JSON text with a format number so that later versions can still read it. A file edited by hand or cut short cannot be read safely.
fix: If the file was written by a newer version, update SIMILERA. Otherwise restore the file from a copy or undo the hand edit that broke it.
hint: The .simsch file is damaged, edited by hand, or from a newer version of SIMILERA.
## TIM-001 not-applied
title: A timing constraint that the open-source flow does not apply
what: The constraints file has a timing command that the open-source place-and-route tool reads and then ignores: create_generated_clock, set_clock_groups, set_false_path, set_multicycle_path, set_max_delay, set_min_delay, set_input_delay or set_output_delay. Only create_clock is applied. The timing report is the same with or without the line.
why: Vivado applies these commands; the open flow does not (yet). A path you marked as false is still timed and still shows in the report; input and output delays are not timed at all, and every path is timed for one clock cycle.
fix: Keep the line if the file is also used with Vivado; it does no harm. Do not rely on it here: read the report with the line in mind. Between unrelated clocks, use a synchroniser (two flip-flops for one bit, a handshake or a FIFO for data) instead of relying on a false path.
example: set_false_path -from [get_clocks clk_a] -to [get_clocks clk_b]   ;# read, not applied
see: TIM-002
hint: The open flow ignores this timing command: the report times the paths as if the line were not there.

## TIM-002 option-ignored
title: An option of create_clock is ignored
what: The create_clock line has an option the open flow ignores: a -waveform with another duty cycle or phase than 50 % starting at 0. The period is used; the clock is timed as a 50 % clock from 0. (The options of Digilent's master XDC line, -add, -name and -waveform {0 5}, are accepted without a message.)
why: A clock with another duty cycle has less time for paths between its two edges. The open flow does not know about it, so such paths can look faster than they are.
fix: Use the plain form when the clock is a normal 50 % clock: create_clock -period 10.000 [get_ports clk]. Keep -waveform only when the file is also used with Vivado, and remember that the report here does not use it.
example: create_clock -period 10.000 -waveform {0 5} [get_ports clk]
see: TIM-001
hint: Only the period is used: the clock is timed as 50 % from 0.

## TIM-003 pins-target
title: create_clock names a pin
what: The create_clock line uses get_pins (a pin of a cell, such as an MMCM output). The open-source place-and-route tool cannot take a pin as a clock target and stops with an error.
why: The tool reads clock targets as ports of the top module or as nets. A clock that an MMCM or a PLL makes gets its constraint by itself from the input clock, so it needs no line of its own.
fix: Constrain the clock input port of the board (get_ports) and remove the get_pins line. For a clock made by an MMCM, nothing more is needed.
example: create_clock -period 10.000 [get_ports clk]
see: TIM-004
hint: Use [get_ports <clock port>]; an MMCM's output clocks are derived by themselves.

## TIM-004 not-a-port
title: The clock target is not a port of the top module
what: create_clock names a port that the top module does not have (or a target the tool does not read), so the line constrains nothing.
why: A misspelt or renamed clock port leaves the real clock without a constraint: it is then timed at the default 100 MHz, which may be too fast or too slow for your design.
fix: Use the exact name of the clock input of the top module, as in the port list.
example: create_clock -period 10.000 [get_ports clk]
see: TIM-007
hint: Check the port name: the clock is otherwise timed at the default 100 MHz.

## TIM-005 period-invalid
title: create_clock has no usable period
what: The create_clock line has no -period, or its value is not a number of nanoseconds above zero.
why: Without a period the clock has no target to be timed against.
fix: Give the period in nanoseconds: 10.000 for 100 MHz, 20.000 for 50 MHz.
example: create_clock -period 10.000 [get_ports clk]
see: TIM-004
hint: Add -period <ns>, for example -period 10.000 for 100 MHz.

## TIM-006 same-port-twice
title: Two create_clock lines for the same port
what: The same port has a clock at two lines of the constraints file. The open-source place-and-route tool stops on it ("found multiple clock constraints"), so Implementation is not started.
why: Only one period can be used for a port.
fix: Keep one create_clock line per clock port.
example: create_clock -period 10.000 [get_ports clk]
see: TIM-004
hint: Keep one create_clock line per port.

## TIM-007 default-clock
title: A clock was timed at the default 100 MHz
what: A clock of the design has no create_clock, so the place-and-route tool timed it at its default of 100 MHz.
why: The default is a guess. If the clock really runs faster, a design that fails timing can show as passing; if it runs slower, the tool works harder than needed.
fix: Add a create_clock line for the clock input with its real period (the board's oscillator: 10.000 ns on the Nexys A7). A clock made by logic (a counter that divides the clock) is better replaced by a clock enable.
example: create_clock -period 10.000 [get_ports clk]
see: TIM-004, LNT-008, LNT-009
hint: Add create_clock -period <ns> [get_ports <clock port>] with the real period.

## TIM-008 primitive-in-sv
title: A Xilinx primitive is instantiated in a SystemVerilog file
what: A .sv file instantiates a Xilinx primitive (MMCME2, PLLE2, BUFG, IBUF ...). The SystemVerilog reader of the open flow does not know the primitives, and it cannot pass real-valued parameters such as CLKIN1_PERIOD = 10.0 or CLKFBOUT_MULT_F = 10.0 to them, so synthesis stops.
why: The reader turns parameters into bits and has no way to keep a real number for a cell it does not know. Verilog files are read by the other reader, which keeps them.
fix: Put the clocking primitives in a small Verilog (.v) module of their own (a clock wrapper, as Vivado's clocking wizard makes) and instantiate that module in your SystemVerilog design. SIMILERA reads a .v file that instantiates primitives first, with the Verilog reader.
example: // clkgen.v
  module clkgen (input clk, output clk50, output locked);
    wire fb, c0;
    MMCME2_ADV #(.CLKIN1_PERIOD(10.0), .CLKFBOUT_MULT_F(10.0), .CLKOUT0_DIVIDE_F(20.0)) u_mmcm (.CLKIN1(clk), .CLKFBIN(fb), .CLKFBOUT(fb), .CLKOUT0(c0), .LOCKED(locked) /* ... */);
    BUFG u_bg (.I(c0), .O(clk50));
  endmodule
see: TIM-007
hint: Move the MMCM or PLL into a .v wrapper module and instantiate the wrapper.

## TIM-009 default-clock-slow
title: A clock without create_clock is slower than the default it was timed at
what: A clock of the design has no create_clock line, so the place-and-route tool timed it at the default (100 MHz, or the period of the file's first create_clock), and the design does not reach that speed on this clock. This is a warning only: the bitstream is written. Such clocks are often made by logic, for example a debounced button or a counter bit used as a clock.
why: The tool cannot know how fast a clock made by logic really runs, so it uses the default. A button pressed by hand or a divided clock runs far slower than 100 MHz, and then the result is fine. Only a clock that really runs at the default speed or faster would make the design misbehave.
fix: Nothing is needed for a slow clock. To get a meaningful timing report, give the clock a create_clock with its real period, or better: clock all registers from the board clock and use the button or the counter as a clock enable (if (pulse) ... inside always @(posedge clk)).
example: // a pulse used as a clock (timed at 100 MHz by default)
  always @(posedge btn_pulse) q <= d;
  // the board clock with the pulse as an enable
  always @(posedge clk) if (btn_pulse) q <= d;
see: TIM-007, TIM-010
hint: The bitstream is written. A slow clock made by logic is fine; a clock enable is better.

## TIM-010 clock-fails-timing
title: A clock with create_clock fails timing
what: A clock that has a create_clock line does not reach the frequency of its period: the slowest path between its registers takes longer than one clock period. Implementation stops here and no bitstream is written, unless the project allows timing failures.
why: The create_clock line says how fast the clock really runs on the board. If a path is slower than the period, a register can catch a value before it has settled and the design can behave wrongly on the board, even though the simulation passed.
fix: Look at the timing report for the slowest path and shorten it: register an intermediate result (pipelining), simplify the logic, or lower the clock (a larger -period, or a clock enable that acts every second cycle). To try the design on the board anyway, tick "Write the bitstream even when a constrained clock fails timing" in Settings > Project (timing_allow_fail=1 in similera.proj); the build then gives this message as a warning.
example: create_clock -period 20.000 [get_ports clk]   // 50 MHz instead of 100 MHz
see: TIM-009, NPR-001
hint: Shorten the slowest path or lower the clock; Settings > Project can let the build go on.
## LNT-011 clock-crossing
title: A signal crosses to an unrelated clock without a synchroniser
what: A flip-flop clocked by one clock takes a value from flip-flops of another clock that comes from a different clock input, either through logic or into a single flip-flop whose output is used right away. Clocks that an MMCM or PLL makes from the same input are related; the place-and-route tool times the paths between them, and they are not reported here.
why: Two unrelated clocks have no fixed phase, so the receiving flip-flop can sample the value just while it changes and take a while to settle (metastability). A bus is worse: its bits can be caught in different cycles, so the receiver sees a value that was never sent. The timing report cannot help: it times such a path like any other.
fix: For one bit (a flag, a level), pass it through two flip-flops in a row clocked by the receiving clock and use only the second. For a value of several bits, send it with a handshake (a request bit that is synchronised, then the data that has been stable for a while) or through a FIFO with two clocks. A counter can cross in Gray code.
example: always @(posedge clk_b) begin flag_s1 <= flag_a; flag_s2 <= flag_s1; end
  always @(posedge clk_b) if (flag_s2) count_b <= count_b + 1;
see: LNT-010, TIM-001
hint: One bit: two flip-flops in the receiving clock (s1 <= x; s2 <= s1;); data: a handshake or a two-clock FIFO.
## LNT-012 wide-register
title: A register is wider than 64 bits (slow in Board Simulation)
what: A register of more than 64 bits, for example a 640-bit vector that holds one bit per brick or per cell of a grid. The board does not mind: each bit is a flip-flop, and the logic around it is the same either way.
why: Board Simulation runs the design with Verilator, which works on 64 bits at a time. Every read, mask or write of a 640-bit register handles all ten of its 64-bit words, on every clock where it is used, so a wide register that is read each clock slows the whole simulation. In SIMILERA's Logo breaker sample, a 640-bit brick map was the cause of about 5 % of the run time.
fix: If the design uses one part of the register at a time (one row, one cell), keep it as an array of narrower words and pick the word by an index. Name the parts by fields of the index, not by a number that needs a division: {row, column} rather than row * 40 + column, because a variable division by 40 becomes a large divider in synthesis. Leave the register as it is if every bit is needed at once.
example: reg [39:0] alive [0:15];            // 16 rows of 40 bricks
  always @(posedge clk) if (hit) alive[key[9:6]][key[5:0]] <= 1'b0;   // key = {row, column}
see: LNT-003
hint: An array of words (reg [39:0] m [0:15]) indexed by {row, column} simulates faster than one wide vector.

## LAB-010 lab-file-invalid
title: The lab file cannot be read
what: SIMILERA could not read the lab file (lab.simlab in the project, or a file given to similera-cli lab validate), so the Lab panel shows the built-in Lab 1 instead.
why: Lab files are strict JSON. A missing comma or quote, a key SIMILERA does not know (often a typo, such as "requries"), a missing field (id, title, body), a "format" newer than this SIMILERA, an unknown action in "do", or a file path that leaves the project folder all stop the reading, so a mistake is never silently ignored.
fix: Run similera-cli lab validate lab.simlab: it names the cell and the key. Compare with the built-in Lab 1 (similera-cli lab builtin lab1). Save the file; the Lab panel reads it again within a few seconds.
example: [LAB-010] cell 3 (step): unknown field `requries`, expected one of `id`, `part`, `title`, `body`, `code`, `do`, `check`, `requires`
see: LAB-011, LAB-017
hint: The lab file is strict JSON: run "similera-cli lab validate" on it to find the line to fix.

## LAB-011 lab-duplicate-id
title: An id is used twice in the lab file
what: Two parts or cells of the lab file have the same id.
why: Each step's progress and each "requires" entry is found by its id, so ids must be unique in the file.
fix: Give one of them another id (1 to 32 of a-z, 0-9, _ and -). Ids of steps already ticked by students should not change: change the new one.
example: [LAB-011] the id "a1" is used twice
see: LAB-010
hint: Two parts or cells share an id: rename the newer one.

## LAB-017 lab-unknown-step
title: A step requires a step that does not exist
what: A step's "requires" list names an id that is not a cell of the lab file.
why: Usually a typo, or a step that was renamed or removed.
fix: Correct the id in "requires", or remove it from the list.
example: [LAB-017] step "b6" requires "b9", which the lab does not have
see: LAB-010
hint: A "requires" entry names a step the lab does not have.

## LAB-020 lab-session-key-invalid
title: The session key is too short
what: A TA session key typed into the Lab panel or into Check Submissions, given to similera-cli lab code --key, or found on a line of a keys file (lab verify --keys) has fewer than 10 characters.
why: The session key makes the submission code something only the TAs can compute. A short key can be guessed by trying every possibility, so SIMILERA refuses it. Spaces and - do not count; the message never repeats the key.
fix: Use the key the instructor made with similera-cli lab key new (16 characters such as 7K3M-Q9TV-2XHD-8RWN). In a keys file, put one key per line, then optionally spaces and a label; lines starting with # are comments.
example: [LAB-020] a session key needs at least 10 characters (spaces and - do not count): use the key the instructor made with similera-cli lab key new
see: LAB-010
hint: Use the 16-character key from similera-cli lab key new; spaces and - do not count.

## WEB-001 not-in-browser
title: Not available in the browser version
what: You chose an action of SIMILERA Web (the version that runs in a web browser) that needs a program of the desktop SIMILERA: synthesis (Yosys), implementation (nextpnr), the bitstream (fpga-as), the design check, the RTL schematic, the Verilator build of the board simulation, the Device view, Check Environment, or loading a board over USB. The browser version does not have these programs, so nothing was run.
why: The desktop SIMILERA brings these tools as Windows programs. A web page cannot start programs on your computer, and the browser versions of the tools are not part of SIMILERA Web 1.0.0. Editing, the waveform editor, opening a VCD file, the schematic editor, the lab notebook and the message explanations work in the browser.
fix: Take the project to a computer with the desktop SIMILERA: File > Archive Project... saves the whole project as one .zip file; open that zip in the desktop SIMILERA and run the step there. File > Export Project for Vivado is the other way out.
example: [WEB-001] Run Synthesis is not available in SIMILERA Web: it needs Yosys, part of the desktop SIMILERA.
hint: This step runs in the desktop SIMILERA: save the project as a zip (File > Archive Project...) and open it there.

## WEB-002 board-part-not-in-browser
title: A board part is not simulated in the browser
what: The board simulation of SIMILERA Web (the version that runs in a web browser) simulates only the LEDs, the RGB LEDs, the seven-segment display, the push buttons (with CPU reset), the slide switches, the serial lines (Serial Monitor) and the VGA picture. Your design also uses other parts of the board, such as the audio output, the microphone, Ethernet, PS/2, the microSD card, the Quad-SPI flash, the sensors or a Pmod header. Those parts are left out of the run.
why: In a browser the simulator is slower than on the desktop and the run must stay small. The design still simulates: the inputs of the left-out parts are held at their idle level (for example the PS/2 clock high) and their outputs are not drawn on the board.
fix: Nothing has to change for the parts that are simulated. To see the other parts, open the project in the desktop SIMILERA (File > Archive Project... saves it as a .zip), which simulates every part of the board.
example: [WEB-002] Not simulated in the browser: accelerometer (acl_miso, acl_mosi, acl_sclk, acl_csn).
hint: The browser simulates the LEDs, the RGB LEDs, the seven-segment display, the buttons, the switches, the serial lines and the VGA picture; the desktop SIMILERA simulates every part.

## WEB-003 live-not-in-this-page
title: Live board simulation cannot run in this page
what: You chose Live in the Board Simulation of SIMILERA Web (the version that runs in a web browser), but this page cannot run a live simulation. A live run sends your clicks on the switches and buttons into the simulation while it runs, and that needs memory shared between the page and the simulator (SharedArrayBuffer). The browser gives shared memory only to a page that is "cross-origin isolated", and this page is not, so nothing was started.
why: A browser makes a page cross-origin isolated only when its server sends two headers with it (Cross-Origin-Opener-Policy: same-origin and Cross-Origin-Embedder-Policy: require-corp), or when the browser has no SharedArrayBuffer at all. The official SIMILERA Web page sends both; a copy served from another place, a page opened from a file, or an older browser may not.
fix: Use Simulate: it runs the board for the run length in the Run settings, with the switch and button changes you recorded, and works in every page. For Live, open SIMILERA Web from its official address, or have the server that hosts your copy send the two headers. The desktop SIMILERA runs Live without this need: File > Archive Project... saves the project as a .zip to open there.
example: [WEB-003] Live board simulation cannot run in this page: the page is not cross-origin isolated (the server must send the headers Cross-Origin-Opener-Policy: same-origin and Cross-Origin-Embedder-Policy: require-corp).
hint: Simulate works here; Live needs a cross-origin isolated page (or the desktop SIMILERA).

## BB-001 end-not-there
title: A wire or part points to a place that is not there
what: A wire ends at a hole, a board pin or a module pin that this breadboard does not have, or two parts have the same name.
why: This happens after a change of the breadboard's size or of the FPGA board, or after the file breadboard.json was changed by hand.
fix: Drag the end of the wire to a hole that exists, or delete it. Give each part its own name in breadboard.json.
hint: Move or delete the wire end that is marked.

## BB-002 short-circuit
title: Plus and ground are joined
what: The wires join the supply (+3.3 V or +5 V) and ground directly, or a switch does so when it is closed.
why: The five holes of a column are one piece of metal, and so is each rail. Two wires in the same column are joined even when they look apart. On the desk a short circuit makes the supply switch off or a wire and the USB port hot.
fix: Follow the marked holes from + to ground and move one of the wires to another column. For a switch, one side goes to the supply and the other to the signal, with a resistor to the other level.
see: BB-003
hint: The holes of one column are joined: one of the marked wires belongs in another column.

## BB-003 hole-taken
title: Two things in one hole
what: A hole of the breadboard holds one wire end or one leg, and here two are drawn in it.
why: The spring inside a hole grips one wire. A second one does not fit, or it opens the contact so that neither is safe.
fix: Use another hole of the same column: the five holes a to e, and the five holes f to j, are joined inside.
hint: Use another hole of the same column.

## BB-004 too-much-voltage
title: Too much voltage at an FPGA pin
what: A wire brings a higher voltage to a pin of the FPGA board than the pin takes. The inputs of the small Tang Nano boards take 3.3 V, and some pins only 2.5 V or 1.8 V.
why: A 5 V supply and the 5 V chips of the 74LS family give up to 5 V. An FPGA pin is made of small transistors that this voltage damages for good.
fix: Take the supply of the breadboard from the board's 3.3 V pin and use 74HC chips, which work at 3.3 V. If a part must run at 5 V, two resistors (for example 1 kOhm and 2 kOhm) bring its output down to 3.3 V.
see: BB-011
hint: Supply the breadboard from the 3.3 V pin of the board.

## BB-005 outputs-joined
title: Two outputs work against each other
what: Two outputs are joined, or an output is joined to + or ground.
why: An output pushes its wire to 1 or pulls it to 0. When two of them want different levels, a large current flows from one into the other and the level is not defined. In Verilog this is the error of two drivers on one net.
fix: Give each output its own wire. To combine two outputs, use a gate (an OR chip, an AND chip) or a multiplexer.
hint: Each net takes one output: combine two outputs with a gate.

## BB-006 led-no-resistor
title: An LED without a resistor
what: An LED or a digit is joined between an output and the supply with nothing that limits the current.
why: An LED keeps about 2 V and lets nearly any current through above that. Only the resistor sets the current. Without it, the LED and the output that drives it are overloaded.
fix: Put a resistor of about 330 Ohm in series, on either side of the LED. At 3.3 V that gives about 4 mA ((3.3 V - 2 V) / 330 Ohm), at 5 V about 9 mA.
hint: About 330 Ohm in series with the LED.

## BB-007 led-reversed
title: An LED the wrong way round
what: The short leg of the LED (cathode) is on the side of + and the long leg (anode) on the side of ground, so the LED never lights.
why: An LED conducts in one direction only.
fix: Select the LED and press R: its two legs change places. On the desk the long leg goes to the + side; the flat edge of the case marks the cathode.
hint: Select the LED and press R to turn it round.

## BB-008 input-open
title: An input without a level
what: Nothing gives a level to an input of a chip or of the design. For gates that you do not use, this is only a hint.
why: An open input is not 0. An open input of a 74LS chip usually acts like a 1, one of a 74HC chip picks up noise and changes at random, and the chip can use more current. SIMILERA shows an open input as not known, for both families.
fix: Join the input to the signal it needs. Join inputs that are not used to ground or to +.
see: BB-009
hint: Join unused inputs to ground or +.

## BB-009 no-pull-resistor
title: A button or switch leaves the wire open
what: The button or switch gives a level only when it is closed. When it is open, nothing holds the wire at the other level.
why: A push button joins two wires while it is pressed and does nothing else. The input then has no level while the button is up.
fix: Add a resistor of about 10 kOhm from the wire to the other level: to + if the button goes to ground, to ground if it goes to +. For a pin of a Tang Nano board, the pin's own pull-up does the same: the Pins page writes it into the pin file.
example: IO_LOC "btn" 44;
  IO_PORT "btn" IO_TYPE=LVCMOS33 PULL_MODE=UP;
see: BB-008
hint: About 10 kOhm to the other level, or the FPGA pin's own pull-up.

## BB-010 chip-no-supply
title: A chip without supply or ground
what: A chip or module has no + or no ground, so it cannot work. All its outputs are shown as not known.
why: Each 74-series chip needs both pins joined. Most have ground at the last pin of the lower row and + at the last pin of the upper row (7 and 14, or 8 and 16). The 7483 is different: + is pin 5 and ground is pin 12.
fix: Join the pin named in the message to the rail. If the rail itself has no level, join it to the supply first; the two rails at the top and at the bottom are not joined inside the breadboard.
hint: Join both supply pins of each chip.

## BB-011 wrong-supply
title: The supply does not suit the chip family
what: The chip gets a voltage outside the range of its family: 4.75 V to 5.25 V for 74LS, 2 V to 6 V for 74HC. A 74LS chip on 3.3 V does not work in the simulation either: its outputs are unknown.
why: The two families have the same pins and the same functions but are made differently. The Pmod connectors of the Nexys A7 give 3.3 V only.
fix: At 3.3 V use the 74HC type (right-click the chip to change it). With a 5 V supply and no FPGA board, both work.
see: BB-004, BB-019
hint: Use a 74HC chip at 3.3 V.

## BB-012 pin-not-for-design
title: This pin of the board cannot be used
what: The wire goes to a pin that the board needs for itself, for example for loading the FPGA or for its flash memory, or to a pin that is already taken.
why: Not every pin on the edge of a small board is free. A design that drives such a pin can stop the board from being loaded again.
fix: Move the wire to another pin. Point at a pin to see its voltage and what else is on it.
hint: Move the wire to a free pin.

## BB-013 low-bank-voltage
title: The pin's voltage is too low for an LED
what: The pin belongs to a group (a bank) that runs at 1.8 V or 2.5 V. A 1 at this pin is only that high.
why: An LED needs about 2 V before it lights, and a white or blue one about 3 V.
fix: Use a pin of a 3.3 V bank. Point at a pin to see its voltage.
hint: Use a 3.3 V pin for the LED.

## BB-014 pin-shared
title: The pin is also used on the board
what: The pin on the edge is joined to a part on the board too, such as its own LED or button.
why: Small boards have few pins and use some of them twice.
fix: This is allowed. Remember that the board's part follows the same signal, and that a button on the board can change the level.
hint: Allowed: the board's own part follows the same signal.

## BB-015 pin-no-port
title: The wired pin has no port of the design
what: A wire goes to this pin, but the project's pin file does not join a port of the top module to it.
why: The breadboard and the design meet in the pin file (.cst). Without a line there, the FPGA leaves the pin alone.
fix: Open the Pins page beside the drawing: choose the port, or accept the proposal. SIMILERA writes the line into the pin file.
example: IO_LOC "led[0]" 41;
  IO_PORT "led[0]" IO_TYPE=LVCMOS33;
see: BB-012
hint: Choose the port on the Pins page.

## BB-016 leg-loose
title: A leg is not connected
what: The part has a leg in a column where nothing else is, so no current can flow through it.
why: A part works only when both of its sides are joined to something. Often the wire is one column off.
fix: Move the wire or the part so that they share a column.
hint: Is the wire one column off?

## BB-017 wire-colour
title: An unusual colour for a supply wire
what: Red is usual for + and black for ground. The colour changes nothing for the circuit.
why: People who look for a fault trust these two colours first.
fix: Right-click the wire to choose another colour, or leave it as it is.
hint: Red for +, black for ground.

## BB-018 parts-overlap
title: Two parts lie on each other
what: The bodies of two parts overlap, or a part covers a hole that a wire uses. The holes are free, but the parts do not fit on a real breadboard.
why: A chip, a display or a switch is wider than its legs.
fix: Move one of them, or use another hole of the same column for the wire.
see: BB-003
hint: Leave room for the bodies of the parts.

## BB-019 levels-differ
title: Voltage levels that do not suit each other
what: Parts that are joined mean different voltages by 0 and 1: 74LS and 74HC chips are mixed, a Pmod pin (3.3 V) goes to a 74LS chip (5 V), or a 3.3 V pin drives a 74HC chip that runs on 5 V.
why: The 1 of a 74LS output may be as low as 2.5 V. A 74HC input wants about 0.7 times its supply: more than 3.15 V when the chip runs on 4.5 V, and still more on 5 V. Such a circuit may work on one desk and fail on the next. In the other direction, 5 V from a chip damages an FPGA pin made for 3.3 V.
fix: Use one family for all chips (right-click a chip). Beside an FPGA board use 74HC chips on the board's 3.3 V.
see: BB-011, BB-004
hint: Use one chip family: 74HC on 3.3 V beside an FPGA board.
