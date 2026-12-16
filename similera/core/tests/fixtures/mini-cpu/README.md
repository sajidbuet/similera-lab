# MINI-CPU: a small 8-bit accumulator machine (test and teaching fixture)

Copyright (c) 2026 Sajid Muhaimin Choudhury. The licence line is added once the author has chosen the project licence (`CLAUDE.md` section 3).

Original design written for SIMILERA (2026-12-03). It is **clean-room**: it was written without reading the EEE 304 book code or any other course CPU, and it replaces
that code as the default fixture because the book sources are never committed (author decision, `docs/research/43-gui-feature-specs.md` OQ-8). The Nexys A7 pin
names in `mini_cpu.xdc` are board facts from Digilent's master XDC files (MIT licence, "Copyright (c) 2017 Digilent"), see `THIRD_PARTY.md`.

## What is in it
| File | Part | Teaching point |
|---|---|---|
| `mini_defs.svh` | instruction set, opcodes as macros | one shared definition for ROM, control unit and tests |
| `mini_rom.sv` | 16 x 8 program memory (`case`), the program in comments | combinational ROM, how a program is data |
| `mini_ram.sv` | 16 x 8 data memory, one clocked write port, asynchronous read | maps to distributed RAM (RAM32M) |
| `mini_alu.sv` | add, subtract, pass, shift, zero detect | combinational datapath block |
| `mini_ctrl.sv` | Moore FSM: FETCH, DECODE, EXEC, HALT, `enum`, `always_ff` and `always_comb` | control signals from state and opcode |
| `mini_cpu.sv` | datapath registers (pc, ir, mdr, acc, zero flag, out register) plus the above | bus-free register-transfer design, **clock enable** on every register |
| `mini_sync.sv`, `mini_debounce.sv`, `mini_ce_gen.sv` | synchroniser, debounce with single-pulse output, speed control | crossing clock domains, one clock and many speeds, no divided clock |
| `mini_board_top.sv` | Nexys A7 top | LED mapping, button and switches |
| `tb_mini_cpu.sv` | self-checking testbench, simulation top, writes `tb_mini_cpu.vcd` | 32 checks: OUT sequence, exact cycle count, memories, hold in HALT, reset in mid-run, random clock enable |
| `tb_mini_cpu_ports.sv` | **netlist-safe** variant of `tb_mini_cpu.sv`: ports only, no hierarchical reference into the RTL, simulation top `tb_mini_cpu_ports`, writes `tb_mini_cpu_ports.vcd` | 30 checks (the 32 minus the two `dut.u_ram.mem[n]` checks; the same term is also dropped from the last check). Runs on the RTL and, unchanged, on the Yosys-mapped netlist with `cells_sim.v` (probe TS, block GS-14): `tb_mini_cpu.sv` does not elaborate on the netlist (3 `Unable to bind` errors) |
| `tb_mini_board.sv` | board top test (small counters) | 10 checks: manual stepping, glitch rejection, LED mapping, reset button |

Instruction word: `[7:4]` opcode, `[3:0]` operand. Instructions: NOP, LDI, LDA, STA, ADD, SUB, ADDI (sign-extended), SHL, JMP, JZ, JNZ, OUT, HLT. One instruction takes 3 enabled cycles.

The program adds 5+4+3+2+1 in a loop and shows each partial sum on the output register: **5, 9, 12, 14, 15**, then 15 again and HALT (47 instructions, 141 enabled cycles to the halt state).

## Board use (Nexys A7-100T; **not yet confirmed on the board by the author**)
`cpu_resetn` (the red CPU RESET button): reset. `sw[0]` fast (100 MHz, the result appears at once), `sw[1]` manual (press the centre button for one step), neither switch up: slow, about 6 steps per second.
LEDs: `led[7:0]` output register, `led[11:8]` program counter, `led[12]` halted, `led[13]` zero flag, `led[15:14]` state (00 fetch, 01 decode, 10 execute, 11 halt).
What to look for in slow mode: the program counter walks 0..B, the output register shows 5, 9, 12, 14, 15 (binary 00000101, 00001001, 00001100, 00001110, 00001111), then halt LED lit with 15 left on `led[7:0]` and `led[12]` on, `led[15:14]` = 11.

## Run
```
similera-cli simulate <copy of this folder>      # TB RESULT: PASS (32 checks)
similera-cli build    <copy of this folder>      # bitstream build/mini_board_top.bit (3,825,892 bytes)
iverilog -g2012 -s tb_mini_board -o b.vvp tb_mini_board.sv mini_board_top.sv mini_cpu.sv mini_ctrl.sv mini_alu.sv mini_rom.sv mini_ram.sv mini_sync.sv mini_debounce.sv mini_ce_gen.sv && vvp b.vvp
```
