// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// LNT-005: a Verilog always @* that does not assign q on every path infers a latch.
module lint_latch (input a, input sel, output reg q);
  always @* if (sel) q = a;
endmodule

