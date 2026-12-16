# format: 1
# name: Module skeleton (clocked, with reset)
# lang: sv
# description: Empty clocked module with a reset and a data register to start from
# placement: file
# test: elab
# top: my_module
# param: module | Module name | ident | my_module
# param: width | Data width in bits | int | 8 | 1..64
# param: clk | Clock port | ident | clk
# param: rst | Reset port | ident | rst_n
# param: rst_pol | Reset polarity | choice | low | low,high
---
module {{module}} (
  input  logic                 {{clk}},
  input  logic                 {{rst}},
  input  logic [{{width}}-1:0] din,
  output logic [{{width}}-1:0] dout
);
  // sequential logic: one register, replace with your design
  always_ff @(posedge {{clk}}) begin
    if ({{rst_active}}) dout <= '0;
    else                dout <= din;
  end
endmodule