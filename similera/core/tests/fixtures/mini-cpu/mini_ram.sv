// mini_ram.sv -- 16 x 8 data memory: one write port (clocked, enabled), one asynchronous read port.
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module mini_ram (
    input  logic       clk,
    input  logic       we,
    input  logic [3:0] addr,
    input  logic [7:0] din,
    output logic [7:0] dout
);
    logic [7:0] mem [16];

    initial for (int i = 0; i < 16; i++) mem[i] = 8'h00;

    always_ff @(posedge clk) if (we) mem[addr] <= din;

    assign dout = mem[addr];
endmodule
