// mini_defs.svh -- instruction set of MINI-CPU (own design).
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//
// Instruction word, 8 bits:   [7:4] opcode   [3:0] operand (a 4-bit address, or a 4-bit immediate)
//   NOP        no operation
//   LDI  n     acc <= n                      (n zero-extended)
//   LDA  a     acc <= ram[a]
//   STA  a     ram[a] <= acc
//   ADD  a     acc <= acc + ram[a]
//   SUB  a     acc <= acc - ram[a]
//   ADDI n     acc <= acc + n                (n sign-extended: 4'hF means -1)
//   SHL        acc <= acc << 1
//   JMP  a     pc <= a
//   JZ   a     if (zero flag) pc <= a
//   JNZ  a     if (!zero flag) pc <= a
//   OUT        out_reg <= acc                (drives the LEDs on the board)
//   HLT        stop
// The zero flag follows the result of LDI, LDA, ADD, SUB, ADDI and SHL (STA, OUT and the jumps leave it alone).
`ifndef MINI_DEFS_SVH
`define MINI_DEFS_SVH
`define OP_NOP  4'h0
`define OP_LDI  4'h1
`define OP_LDA  4'h2
`define OP_STA  4'h3
`define OP_ADD  4'h4
`define OP_SUB  4'h5
`define OP_ADDI 4'h6
`define OP_JMP  4'h7
`define OP_JZ   4'h8
`define OP_JNZ  4'h9
`define OP_OUT  4'hA
`define OP_SHL  4'hB
`define OP_HLT  4'hF
`endif
