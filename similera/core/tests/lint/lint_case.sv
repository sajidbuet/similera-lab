// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// LNT-004: a case statement without a default branch.
module lint_case (input logic [1:0] s, output logic [1:0] cs);
  always_comb begin
    case (s)
      2'd0: cs = 2'd1;
      2'd1: cs = 2'd2;
    endcase
  end
endmodule

