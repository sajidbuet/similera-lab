# format: 1
# name: Binary counter
# lang: sv
# description: Free-running counter with synchronous reset
# placement: file
# test: elab
# top: counter
# param: module | Module name | ident | counter
# param: width | Counter width in bits | int | 8 | 1..64
# param: clk | Clock port | ident | clk
# param: rst | Reset port | ident | rst_n
# param: rst_pol | Reset polarity | choice | low | low,high
---
module {{module}} (
  input  logic                 {{clk}},
  input  logic                 {{rst}},
  output logic [{{width}}-1:0] q
);
  always_ff @(posedge {{clk}}) q <= {{rst_active}} ? {{width}}'d0 : q + {{width}}'d1;
endmodule