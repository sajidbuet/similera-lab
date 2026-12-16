// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// LNT-001: an always_comb that does not assign q on every path: q depends on its own old value.
module lint_loop (input logic a, input logic sel, output logic q);
  always_comb begin
    if (sel) q = a;
  end
endmodule

