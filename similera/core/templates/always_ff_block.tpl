# format: 1
# name: always_ff block (register with reset)
# lang: sv
# description: Clocked process with a synchronous reset, to insert at the cursor
# placement: cursor
# test: wrap
# top: wrap_t
# param: clk | Clock port | ident | clk
# param: rst | Reset port | ident | rst_n
# param: rst_pol | Reset polarity | choice | low | low,high
# param: reg | Register name | ident | q
# param: next | Next-value expression (a name) | ident | d
# wrap: input logic {{clk}}, input logic {{rst}}, input logic [7:0] {{next}}, output logic [7:0] {{reg}}
---
always_ff @(posedge {{clk}}) begin
  if ({{rst_active}}) begin
    {{reg}} <= '0;
  end else begin
    {{reg}} <= {{next}};
  end
end