// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// VGA picture with its pixel clock made by an MMCM, the way designs for the board usually do it (own code, written for SIMILERA's tests and
// demos). The 100 MHz board clock goes through an MMCME2_BASE; its CLKOUT0 drives the picture through a BUFG, one pixel per clock.
// MODE 0: 640x480 at 60 Hz, CLKOUT0 = 100 MHz * 9.125 / 36.25 = 25.172 MHz (VCO 912.5 MHz).
// MODE 1: 800x600 at 60 Hz, CLKOUT0 = 100 MHz * 10 / 25 = 40 MHz (VCO 1000 MHz).
// The picture: a white border one pixel wide and eight colour bars (white, yellow, cyan, green, magenta, red, blue, black). LD0 lights when the
// MMCM is locked; until then the picture logic is held in reset and the outputs are black with the sync lines idle.
module vga_mmcm #(parameter MODE = 0) (
    input  wire       clk,
    output wire       led0,
    output reg  [3:0] vga_r,
    output reg  [3:0] vga_g,
    output reg  [3:0] vga_b,
    output reg        vga_hs,
    output reg        vga_vs
);
    localparam real MULT = MODE ? 10.0 : 9.125;
    localparam real DIV0 = MODE ? 25.0 : 36.25;
    localparam HA = MODE ? 800 : 640, HFP = MODE ? 40 : 16, HSW = MODE ? 128 : 96, HBP = MODE ? 88 : 48;
    localparam VA = MODE ? 600 : 480, VFP = MODE ? 1 : 10, VSW = MODE ? 4 : 2, VBP = MODE ? 23 : 33;
    localparam HT = HA + HFP + HSW + HBP, VT = VA + VFP + VSW + VBP;
    localparam POL = MODE ? 1'b1 : 1'b0;   // sync pulse level: 800x600 positive, 640x480 negative
    localparam BAR = HA / 8;

    wire fb_out, fb_in, pix_raw, pix, locked;
    MMCME2_BASE #(
        .BANDWIDTH("OPTIMIZED"), .CLKIN1_PERIOD(10.0), .DIVCLK_DIVIDE(1), .CLKFBOUT_MULT_F(MULT), .CLKFBOUT_PHASE(0.0),
        .CLKOUT0_DIVIDE_F(DIV0), .CLKOUT0_PHASE(0.0), .CLKOUT0_DUTY_CYCLE(0.5), .STARTUP_WAIT("FALSE")
    ) mmcm (
        .CLKIN1(clk), .CLKFBIN(fb_in), .CLKFBOUT(fb_out), .CLKFBOUTB(), .CLKOUT0(pix_raw), .CLKOUT0B(), .CLKOUT1(), .CLKOUT1B(),
        .CLKOUT2(), .CLKOUT2B(), .CLKOUT3(), .CLKOUT3B(), .CLKOUT4(), .CLKOUT5(), .CLKOUT6(), .LOCKED(locked), .PWRDWN(1'b0), .RST(1'b0)
    );
    BUFG fb_buf (.I(fb_out), .O(fb_in));
    BUFG pix_buf (.I(pix_raw), .O(pix));
    assign led0 = locked;

    // reset in the pixel clock domain until the MMCM is locked
    reg [1:0] rs = 2'b11;
    always @(posedge pix or negedge locked)
        if (!locked) rs <= 2'b11;
        else rs <= {rs[0], 1'b0};
    wire rst = rs[1];

    reg [10:0] hc = 11'd0, vc = 11'd0;
    // bar number of column x, by comparison (no divider in the logic)
    function [2:0] bar_of(input [10:0] x);
        bar_of = (x >= 7 * BAR) ? 3'd7 : (x >= 6 * BAR) ? 3'd6 : (x >= 5 * BAR) ? 3'd5 : (x >= 4 * BAR) ? 3'd4
               : (x >= 3 * BAR) ? 3'd3 : (x >= 2 * BAR) ? 3'd2 : (x >= BAR) ? 3'd1 : 3'd0;
    endfunction
    function [11:0] pixel(input [10:0] x, input [10:0] y);
        begin
            if (x == 0 || x == HA - 1 || y == 0 || y == VA - 1) pixel = 12'hfff;
            else case (bar_of(x))
                0: pixel = 12'hfff; 1: pixel = 12'hff0; 2: pixel = 12'h0ff; 3: pixel = 12'h0f0;
                4: pixel = 12'hf0f; 5: pixel = 12'hf00; 6: pixel = 12'h00f; default: pixel = 12'h000;
            endcase
        end
    endfunction

    initial begin vga_hs = ~POL; vga_vs = ~POL; {vga_r, vga_g, vga_b} = 12'h000; end
    always @(posedge pix) begin
        if (rst) begin
            hc <= 11'd0; vc <= 11'd0;
            vga_hs <= ~POL; vga_vs <= ~POL; {vga_r, vga_g, vga_b} <= 12'h000;
        end else begin
            if (hc == HT - 1) begin
                hc <= 11'd0;
                vc <= (vc == VT - 1) ? 11'd0 : vc + 11'd1;
            end else hc <= hc + 11'd1;
            vga_hs <= (hc >= HA + HFP && hc < HA + HFP + HSW) ? POL : ~POL;
            vga_vs <= (vc >= VA + VFP && vc < VA + VFP + VSW) ? POL : ~POL;
            {vga_r, vga_g, vga_b} <= (hc < HA && vc < VA) ? pixel(hc, vc) : 12'h000;
        end
    end
endmodule
