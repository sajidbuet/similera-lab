// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// A design that should produce no finding.
module lint_clean (input logic clk, input logic [3:0] d, output logic [3:0] q);
  always_ff @(posedge clk) q <= d;
endmodule

