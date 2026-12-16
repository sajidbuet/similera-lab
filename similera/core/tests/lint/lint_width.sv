// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// LNT-003: a 4-bit value is widened silently into an 8-bit signal.
module lint_width (input logic [3:0] w4, output logic [7:0] wide);
  assign wide = w4;
endmodule

