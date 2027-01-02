`timescale 1ns/1ps
// tb_NAME.sv -- counts how often the LED changes with each button (W = 6 so that it finishes quickly).
module tb_NAME;
    logic clk = 1'b0, btn_s1 = 1'b1, btn_s2 = 1'b1;
    wire led;
    int errors = 0, changes = 0;

    NAME #(.W(6)) dut (.clk(clk), .btn_s1(btn_s1), .btn_s2(btn_s2), .led(led));

    always #5 clk = ~clk;
    always @(led) changes++;

    task automatic count(input string what, input int want);
        repeat (4) @(posedge clk);
        #1; // after the edge, so that exactly 128 edges are counted
        changes = 0;
        repeat (128) @(posedge clk);
        #1;
        if (changes != want) begin
            errors++;
            $display("ERROR: %s: %0d changes of the LED in 128 clocks, expected %0d", what, changes, want);
        end
    endtask

    initial begin
        count("nothing pressed", 4);
        btn_s1 = 1'b0;
        count("S1 held", 16);
        btn_s2 = 1'b0;
        count("S2 held", 0);
        if (led !== 1'b1) begin
            errors++;
            $display("ERROR: S2 held: the LED is not on");
        end
        if (errors == 0) $display("TB RESULT: PASS (4 checks)");
        else $display("TB RESULT: FAIL (%0d errors)", errors);
        $finish;
    end
endmodule
