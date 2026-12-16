// a button used directly in clocked logic (LNT-010), a switch through one flip-flop only (LNT-010), and a button through two (no finding)
module in_async(input wire clk, input wire btnc, input wire btnu, input wire [1:0] sw, output reg [7:0] cnt, output reg [7:0] cnt2, output reg [1:0] mode);
    reg [1:0] sw_q;
    reg u1, u2, u3;
    always @(posedge clk) if (btnc) cnt <= cnt + 1'b1;
    always @(posedge clk) begin sw_q <= sw; mode <= sw_q ^ 2'b01; end
    always @(posedge clk) begin u1 <= btnu; u2 <= u1; u3 <= u2; if (u2 & ~u3) cnt2 <= cnt2 + 1'b1; end
endmodule
