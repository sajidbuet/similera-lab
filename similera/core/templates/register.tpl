# format: 1
# name: Register with reset
# lang: sv
# description: D register with synchronous reset (polarity selectable) and enable
# placement: file
# test: elab
# top: reg_rst
# param: module | Module name | ident | reg_rst
# param: width | Register width in bits | int | 8 | 1..64
# param: clk | Clock port | ident | clk
# param: rst | Reset port | ident | rst_n
# param: rst_pol | Reset polarity | choice | low | low,high
---
module {{module}} #(parameter int W = {{width}}) (
  input  logic         {{clk}},
  input  logic         {{rst}},
  input  logic         en,
  input  logic [W-1:0] d,
  output logic [W-1:0] q
);
  always_ff @(posedge {{clk}}) begin
    if ({{rst_active}})  q <= '0;
    else if (en)         q <= d;
  end
endmodule