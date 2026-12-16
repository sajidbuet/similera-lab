# format: 1
# name: always_comb block (combinational, no latch)
# lang: sv
# description: Combinational process with a default value, to insert at the cursor
# placement: cursor
# test: wrap
# top: wrap_t
# param: out | Output name | ident | y
# param: in | Input name | ident | d
# param: cond | Condition name | ident | sel
# wrap: input logic {{cond}}, input logic [7:0] {{in}}, output logic [7:0] {{out}}
---
always_comb begin
  {{out}} = '0;                      // default value: avoids an inferred latch
  if ({{cond}}) {{out}} = {{in}};
end