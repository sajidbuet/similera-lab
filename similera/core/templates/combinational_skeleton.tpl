# format: 1
# name: Module skeleton (combinational, no clock)
# lang: v
# description: A module of gates with no clock and no reset: two inputs and one output to start from
# placement: file
# test: elab
# top: my_logic
# param: module | Module name | ident | my_logic
---
module {{module}} (
    input  wire a,
    input  wire b,
    output wire y
);
    // combinational logic: replace with your design
    assign y = a & b;
endmodule
