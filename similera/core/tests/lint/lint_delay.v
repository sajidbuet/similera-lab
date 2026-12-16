// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// LNT-006: # delays in a design .v file: read_verilog ignores them silently.
module lint_delay (input clk, input d, output y, output reg q);
  assign #5 y = d;
  always @(posedge clk) q <= #1 d;
endmodule

