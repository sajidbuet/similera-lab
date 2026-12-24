// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// web-test fixture: the practice testbench of the lab-check lab (Check Lab, report 75 P2): prints CHECK <key> count: PASS|FAIL.
module tb_p;
    reg clk = 1'b0;
    wire [3:0] led;
    reg [255:0] key;
    led4 dut (.clk(clk), .led(led));
    always #5 clk = ~clk;
    initial begin
        if (!$value$plusargs("key=%s", key)) key = "none";
        repeat (4) @(posedge clk);
        #1 $display("CHECK %0s count: %s", key, (dut.cnt == 28'd4) ? "PASS" : "FAIL");
        $finish;
    end
endmodule
