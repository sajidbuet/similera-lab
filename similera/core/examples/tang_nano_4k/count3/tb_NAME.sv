// tb_NAME.sv -- testbench: the counter counts, and the button sets it back
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
`timescale 1ns/1ps
module tb_NAME;
    reg clk = 1'b0, btn = 1'b1;
    wire [2:0] led;
    integer errors = 0;
    NAME #(.SLOW_BITS(2)) dut (.clk(clk), .btn(btn), .led(led));
    always #18.5 clk = ~clk;
    initial begin
        repeat (20) @(posedge clk); #1;
        if (led !== 3'd5) begin errors = errors + 1; $display("FAIL: led = %0d after 20 clocks, expected 5", led); end
        btn = 1'b0; repeat (4) @(posedge clk); #1;
        if (led !== 3'd0) begin errors = errors + 1; $display("FAIL: led = %0d with the button pressed, expected 0", led); end
        btn = 1'b1; repeat (10) @(posedge clk); #1;
        if (led !== 3'd2) begin errors = errors + 1; $display("FAIL: led = %0d after the button, expected 2", led); end
        if (errors == 0) $display("TB RESULT: PASS"); else $display("TB RESULT: FAIL (%0d)", errors);
        $finish;
    end
endmodule
