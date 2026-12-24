// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// web-test fixture: runs until it is stopped (no $finish; the project's time limit is 600 s). The delay loop makes no signal changes, so the
// waveform file stays small while the simulator keeps working.
module tb_long;
    reg clk = 1'b0;
    wire led;
    blink dut (.clk(clk), .led(led));
    initial begin
        $display("long testbench started");
        #10 clk = 1'b1;
        forever #1;
    end
endmodule
