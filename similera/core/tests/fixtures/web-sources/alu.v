// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module alu (input wire [3:0] a, output wire [3:0] y);
  reg8 u (.d(a), .q(y));
endmodule
