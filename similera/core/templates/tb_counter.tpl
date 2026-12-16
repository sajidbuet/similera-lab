# format: 1
# name: Testbench with clock and reset
# lang: sv
# description: Checks the counter template against a reference model and prints a result line
# placement: file
# test: sim
# top: tb_counter
# design: counter
# param: module | Name of the counter module under test | ident | counter
# param: width | Counter width in bits | int | 8 | 1..64
# param: clk | Clock port | ident | clk
# param: rst | Reset port | ident | rst_n
# param: rst_pol | Reset polarity | choice | low | low,high
---
`timescale 1ns/1ps
module tb_{{module}};
  logic                 {{clk}} = 1'b0;
  logic                 {{rst}} = {{rst_assert}};
  logic [{{width}}-1:0] q;
  int errors = 0, checks = 0;
  logic [{{width}}-1:0] model = {{width}}'d0;

  {{module}} dut (.{{clk}}({{clk}}), .{{rst}}({{rst}}), .q(q));

  always #5 {{clk}} = ~{{clk}};                 // 100 MHz clock

  always_ff @(posedge {{clk}}) model <= {{rst_active}} ? {{width}}'d0 : model + {{width}}'d1;

  always @(negedge {{clk}}) begin
    checks++;
    if (q !== model) begin
      errors++;
      $display("ERROR: q=%0d expected %0d at %0t", q, model, $time);
    end
  end

  initial begin
    repeat (3) @(posedge {{clk}});
    {{rst}} = {{rst_release}};                  // release reset
    repeat (20) @(posedge {{clk}});
    if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
    else             $display("TB RESULT: FAIL (%0d errors)", errors);
    $finish;
  end
endmodule