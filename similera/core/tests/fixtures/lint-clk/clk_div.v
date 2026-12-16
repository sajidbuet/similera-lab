// a clock divider whose output clocks other flip-flops (LNT-009)
module clk_div(input wire clk, output reg [3:0] led);
    reg [23:0] cnt = 0;
    reg slow = 0;
    always @(posedge clk) begin cnt <= cnt + 1'b1; if (cnt == 0) slow <= ~slow; end
    always @(posedge slow) led <= led + 1'b1;
endmodule
