// a gated clock (LNT-009)
module clk_gate(input wire clk, input wire en, output reg [3:0] led);
    wire gclk = clk & en;
    always @(posedge gclk) led <= led + 1'b1;
endmodule
