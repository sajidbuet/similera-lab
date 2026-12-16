# format: 1
# name: Two-flip-flop synchroniser
# lang: sv
# description: Brings an asynchronous input into the clock domain
# placement: file
# test: elab
# top: sync2ff
# param: module | Module name | ident | sync2ff
# param: clk | Clock port | ident | clk
---
module {{module}} (
  input  logic {{clk}},
  input  logic async_in,
  output logic sync_out
);
  logic meta;
  always_ff @(posedge {{clk}}) begin
    meta     <= async_in;
    sync_out <= meta;
  end
endmodule