# format: 1
# name: Shift register
# lang: sv
# description: Serial-in parallel-out shift register
# placement: file
# test: elab
# top: shift_reg
# param: module | Module name | ident | shift_reg
# param: width | Register width in bits | int | 8 | 2..64
# param: clk | Clock port | ident | clk
# param: rst | Reset port | ident | rst_n
# param: rst_pol | Reset polarity | choice | low | low,high
---
module {{module}} #(parameter int W = {{width}}) (
  input  logic         {{clk}},
  input  logic         {{rst}},
  input  logic         sin,
  output logic [W-1:0] q
);
  always_ff @(posedge {{clk}}) begin
    if ({{rst_active}}) q <= '0;
    else                q <= {q[W-2:0], sin};
  end
endmodule