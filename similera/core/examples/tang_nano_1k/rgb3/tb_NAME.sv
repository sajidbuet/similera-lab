`timescale 1ns/1ps
// tb_NAME.sv -- checks the three colours against a reference counter (W = 5 so that it finishes quickly).
module tb_NAME;
    logic clk = 1'b0;
    wire led_r, led_g, led_b;
    int errors = 0, checks = 0;
    logic [4:0] model = 5'd0;

    NAME #(.W(5)) dut (.clk(clk), .led_r(led_r), .led_g(led_g), .led_b(led_b));

    always #5 clk = ~clk;
    always @(posedge clk) model <= model + 5'd1;

    always @(negedge clk) begin
        checks++;
        if ({led_r, led_g, led_b} !== ~model[4:2]) begin
            errors++;
            $display("ERROR: rgb=%b%b%b expected %b at %0t", led_r, led_g, led_b, ~model[4:2], $time);
        end
    end

    initial begin
        #1999; // between two checks, so that no check comes after the result
        if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
        else $display("TB RESULT: FAIL (%0d errors)", errors);
        $finish;
    end
endmodule
