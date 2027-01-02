`timescale 1ns/1ps
// tb_NAME.sv -- checks led[5:0] against a reference counter (W = 8 so that it finishes quickly).
module tb_NAME;
    logic clk = 1'b0;
    wire [5:0] led;
    int errors = 0, checks = 0;
    logic [7:0] model = 8'd0;

    NAME #(.W(8)) dut (.clk(clk), .led(led));

    always #5 clk = ~clk;
    always @(posedge clk) model <= model + 8'd1;

    always @(negedge clk) begin
        checks++;
        if (led !== ~model[7:2]) begin
            errors++;
            $display("ERROR: led=%b expected %b at %0t", led, ~model[7:2], $time);
        end
    end

    initial begin
        #5999; // between two checks, so that no check comes after the result
        if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
        else $display("TB RESULT: FAIL (%0d errors)", errors);
        $finish;
    end
endmodule
