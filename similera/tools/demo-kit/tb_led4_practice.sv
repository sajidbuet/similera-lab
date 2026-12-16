`timescale 1ns/1ps
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// tb_led4_practice.sv -- the practice testbench of Lab 1 (demo), handed out with the lab and run by Check Lab. Two check groups:
//   count  while sw0 = 0 the LEDs follow a 6-bit reference counter (led = its bits 5 to 2)
//   hold   while sw0 = 1 the LEDs keep the value they had when sw0 went to 1
// It prints one line per group, CHECK <key> <group>: PASS or CHECK <key> <group>: FAIL <text>; SIMILERA passes the key as +key=<word>.
// The marking testbench checks the same groups with other inputs.
module tb_led4_practice;
    logic clk = 1'b0, sw0 = 1'b0;
    wire [3:0] led;
    string key = "none";
    logic [5:0] model = 6'd0;
    logic [3:0] held;
    int count_checks = 0, count_errors = 0, hold_checks = 0, hold_errors = 0;

    led4 #(.W(6)) dut (.clk(clk), .sw0(sw0), .led(led));

    always #5 clk = ~clk;
    always @(posedge clk) if (!sw0) model <= model + 6'd1;

    task automatic report(input string group, input int checks, input int errors);
        if (checks > 0 && errors == 0) $display("CHECK %s %s: PASS", key, group);
        else $display("CHECK %s %s: FAIL %0d of %0d checks wrong", key, group, errors, checks);
    endtask

    initial begin
        void'($value$plusargs("key=%s", key));
        // count: 120 clock periods with sw0 = 0, checked at every falling edge
        repeat (120) begin
            @(negedge clk);
            count_checks++;
            if (led !== model[5:2]) count_errors++;
        end
        // hold: sw0 goes to 1 on a falling edge (away from the counter's rising edge) for 120 clock periods
        sw0 = 1'b1;
        held = led;
        repeat (120) begin
            @(negedge clk);
            hold_checks++;
            if (led !== held) hold_errors++;
        end
        report("count", count_checks, count_errors);
        report("hold", hold_checks, hold_errors);
        $finish;
    end
endmodule
