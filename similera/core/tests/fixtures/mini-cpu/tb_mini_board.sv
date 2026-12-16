`timescale 1ns/1ps
// tb_mini_board.sv -- checks the board top: synchronisers, debounce, manual stepping, LED mapping (small SLOW_BITS and DEBOUNCE_CYCLES so that it is quick).
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Not the project's simulation top (that is tb_mini_cpu); run it with: iverilog -g2012 -s tb_mini_board -o b.vvp tb_mini_board.sv mini_*.sv && vvp b.vvp
module tb_mini_board;
    logic clk = 1'b0;
    logic cpu_resetn = 1'b0;
    logic [1:0] sw = 2'b10;        // manual
    logic btnc = 1'b0;
    wire [15:0] led;

    mini_board_top #(.SLOW_BITS(3), .DEBOUNCE_CYCLES(4)) dut (.clk(clk), .cpu_resetn(cpu_resetn), .sw(sw), .btnc(btnc), .led(led));
    always #5 clk = ~clk;

    int checks = 0, errors = 0;
    task automatic check(input bit ok, input string what);
        checks++;
        if (!ok) begin errors++; $display("ERROR: %s (t=%0t)", what, $time); end
    endtask

    task automatic press_button(input int hold_cycles);
        btnc = 1'b1; repeat (hold_cycles) @(posedge clk);
        btnc = 1'b0; repeat (12) @(posedge clk);
    endtask

    wire [1:0] st = led[15:14];
    wire [3:0] pcv = led[11:8];

    initial begin
        repeat (6) @(posedge clk);
        cpu_resetn = 1'b1; repeat (6) @(posedge clk);
        check(st == 2'd0 && pcv == 4'd0, "after reset release in manual mode the machine waits in FETCH, pc 0");
        repeat (40) @(posedge clk);
        check(st == 2'd0 && pcv == 4'd0, "no enable without a button press in manual mode");

        press_button(2);                     // shorter than the debounce time: ignored
        check(st == 2'd0, "a glitch shorter than the debounce time is ignored");

        press_button(10);                    // one clean press: one state step
        check(st == 2'd1 && pcv == 4'd1, "one press: FETCH -> DECODE, pc incremented");
        press_button(10);
        check(st == 2'd2, "second press: DECODE -> EXEC");
        press_button(10);
        check(st == 2'd0 && pcv == 4'd1 && led[7:0] == 8'd0, "third press: instruction done (LDI 5), back in FETCH, pc 1");

        // fast mode: run to the end
        sw = 2'b01;
        repeat (400) @(posedge clk);
        check(led[12] == 1'b1, "halted LED lit in fast mode");
        check(led[7:0] == 8'd15, "LEDs show the result 15");
        check(led[15:14] == 2'd3, "state LEDs show HALT");

        // reset button returns to the start
        sw = 2'b10; cpu_resetn = 1'b0; repeat (8) @(posedge clk); cpu_resetn = 1'b1; repeat (8) @(posedge clk);
        check(led[12] == 1'b0 && led[7:0] == 8'd0 && st == 2'd0 && pcv == 4'd0, "reset button restarts: LEDs cleared");

        if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
        else $display("TB RESULT: FAIL (%0d of %0d checks failed)", errors, checks);
        $finish;
    end
    initial begin #200_000; $display("TB RESULT: FAIL (timeout)"); $finish; end
endmodule
