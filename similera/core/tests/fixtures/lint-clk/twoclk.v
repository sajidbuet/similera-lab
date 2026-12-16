// twoclk_top.v -- N-07 timing fixture: an MMCM makes clk50 (50 MHz) from clk (100 MHz); a second, unrelated input clock clk2 (125 MHz).
// Crossings, on purpose: clk -> clk50 through logic (bx <= a ^ b; related clocks, the timer checks it), clk -> clk2 through a two-flip-flop
// synchroniser (s1, s2: correct for one bit), and clk -> clk2 through logic without a synchroniser (d2 <= a[3:0] + 1: wrong).
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
module twoclk_top (input clk, input clk2, input [1:0] sw, output [15:0] led);
    wire fb, c0u, clk50, locked;
    MMCME2_ADV #(.CLKIN1_PERIOD(10.0), .CLKFBOUT_MULT_F(10.0), .CLKOUT0_DIVIDE_F(20.0), .DIVCLK_DIVIDE(1)) u_mmcm (
        .CLKIN1(clk), .CLKIN2(1'b0), .CLKINSEL(1'b1), .CLKFBIN(fb), .CLKFBOUT(fb), .CLKOUT0(c0u), .LOCKED(locked),
        .PWRDWN(1'b0), .RST(1'b0), .DADDR(7'd0), .DCLK(1'b0), .DEN(1'b0), .DI(16'd0), .DWE(1'b0), .PSCLK(1'b0), .PSEN(1'b0), .PSINCDEC(1'b0));
    BUFG u_bg (.I(c0u), .O(clk50));
    reg [31:0] a = 0, b = 0, bx = 0, c = 0;
    reg [1:0] sw_r = 0;
    reg s1 = 0, s2 = 0;
    reg [3:0] d2 = 0;
    always @(posedge clk)   begin a <= a + {30'd0, sw_r}; sw_r <= sw; end
    always @(posedge clk50) begin b <= b * 3 + 1; bx <= a ^ b; end
    always @(posedge clk2)  begin c <= c + 1; s1 <= a[31]; s2 <= s1; d2 <= a[3:0] + 4'd1; end
    assign led = {bx[31:24] ^ {c[31:28], d2}, a[31:28] ^ {1'b0, s2, sw}, b[3:0] & {4{locked}}};
endmodule
