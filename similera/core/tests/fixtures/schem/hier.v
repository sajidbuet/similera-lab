// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-6p fixture: a small hierarchical plain-Verilog design (read_verilog keeps the hierarchy; read_slang would flatten it).
module hier_top (input clk, input rst, input [3:0] a, input [3:0] b, output [3:0] y, output zero);
  wire [3:0] s;
  adder4 u_add (.a(a), .b(b), .s(s));
  reg4   u_reg (.clk(clk), .rst(rst), .d(s), .q(y));
  assign zero = (y == 4'd0);
endmodule

module adder4 (input [3:0] a, input [3:0] b, output [3:0] s);
  assign s = a + b;
endmodule

module reg4 (input clk, input rst, input [3:0] d, output reg [3:0] q);
  always @(posedge clk) if (rst) q <= 4'd0; else q <= d;
endmodule
