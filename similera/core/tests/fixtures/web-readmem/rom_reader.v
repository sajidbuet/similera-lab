// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web test fixture (report 78): a 16 x 8 ROM filled by $readmemh from a file in a subfolder of the project (mem/rom.hex), read
// with one clock of latency.
`timescale 1ns/1ps
module rom_reader (
    input  wire       clk,
    input  wire [3:0] addr,
    output reg  [7:0] data
);
    reg [7:0] rom [0:15];
    initial $readmemh("mem/rom.hex", rom);
    always @(posedge clk) data <= rom[addr];
endmodule
