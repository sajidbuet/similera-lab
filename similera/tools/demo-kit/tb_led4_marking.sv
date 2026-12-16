`timescale 1ns/1ps
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// tb_led4_marking.sv -- the marking testbench of Lab 1 (demo). Kept by the TA, never handed out; run with
//   similera-cli lab run <submission zip> --tb tb_led4_marking.sv --groups count,hold --key <a new word> --bundle <dir>
// Same groups as the practice testbench, other inputs: W = 8 (led = bits 7 to 4 of the counter), the pause starts in the middle of an
// LED pattern, and counting resumes after the pause.
//   count  while sw0 = 0 the LEDs follow an 8-bit reference counter that stops while sw0 = 1 (before and after the pause)
//   hold   while sw0 = 1 the LEDs keep the value they had when sw0 went to 1
module tb_led4_marking;
    logic clk = 1'b0, sw0 = 1'b0;
    wire [3:0] led;
    string key = "none";
    logic [7:0] model = 8'd0;
    logic [3:0] held;
    int count_checks = 0, count_errors = 0, hold_checks = 0, hold_errors = 0;

    led4 #(.W(8)) dut (.clk(clk), .sw0(sw0), .led(led));

    always #5 clk = ~clk;
    always @(posedge clk) if (!sw0) model <= model + 8'd1;

    task automatic count_phase(input int periods);
        repeat (periods) begin
            @(negedge clk);
            count_checks++;
            if (led !== model[7:4]) count_errors++;
        end
    endtask

    task automatic report(input string group, input int checks, input int errors);
        if (checks > 0 && errors == 0) $display("CHECK %s %s: PASS", key, group);
        else $display("CHECK %s %s: FAIL %0d of %0d checks wrong", key, group, errors, checks);
    endtask

    initial begin
        void'($value$plusargs("key=%s", key));
        count_phase(333);          // 333 is not a multiple of 16: the pause starts in the middle of a pattern
        sw0 = 1'b1;
        held = led;
        repeat (211) begin
            @(negedge clk);
            hold_checks++;
            if (led !== held) hold_errors++;
        end
        sw0 = 1'b0;
        count_phase(257);          // counting resumes from the held value
        report("count", count_checks, count_errors);
        report("hold", hold_checks, hold_errors);
        $finish;
    end
endmodule
