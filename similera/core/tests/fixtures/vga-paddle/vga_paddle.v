// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Paddle-and-ball animation on VGA for the board simulation's monitor (own code, written for SIMILERA's demos and tests).
// 640x480 at 60 Hz, a pixel every 4 clocks of the 100 MHz clock. A ball bounces between grey walls at the top and bottom; a cyan paddle on
// the left and an orange paddle on the right send it back. The right paddle follows the ball; the left one does too (a little slower, so it
// sometimes misses) unless SW0 is on: then BTNU and BTND move it. A missed ball scores for the other side and is served again from the
// middle. The scores are on the LEDs: LD7..LD0 the left side's, LD15..LD8 the right side's. The game moves once per frame, after the visible
// part, so a frame never shows half a move. The outputs are registered: the colour and the sync lines are one pixel late together.
module vga_paddle #(parameter integer DX = 10, parameter integer DY = 6) (
    input  wire        clk,
    input  wire        sw0,
    input  wire        btnu,
    input  wire        btnd,
    output reg  [15:0] led = 16'd0,
    output reg  [3:0]  vga_r,
    output reg  [3:0]  vga_g,
    output reg  [3:0]  vga_b,
    output reg         vga_hs,
    output reg         vga_vs
);
    localparam integer HA = 640, HFP = 16, HSW = 96, HBP = 48, HT = 800;
    localparam integer VA = 480, VFP = 10, VSW = 2, VBP = 33, VT = 525;
    localparam integer WALL = 8, PW = 8, PH = 64, B = 8, LX = 24, RX = 608, CX = (HA - B) / 2, CY = (VA - B) / 2;

    reg [1:0] div = 2'd0;
    reg [9:0] hc = 10'd0, vc = 10'd0;
    reg signed [11:0] bx = CX, by = CY, dx = DX, dy = DY;   // ball (top-left corner) and its move per frame
    reg signed [11:0] ly = (VA - PH) / 2, ry = (VA - PH) / 2;  // paddles (top)
    reg [7:0] sl = 8'd0, sr = 8'd0;                          // scores
    wire signed [11:0] x = {2'b00, hc}, y = {2'b00, vc};
    wire en = (div == 2'd0);

    // the colour at the current pixel
    reg [11:0] rgb;
    always @(*) begin
        if (y < WALL || y >= VA - WALL)                                        rgb = 12'h888;  // walls
        else if (x >= bx && x < bx + B && y >= by && y < by + B)              rgb = 12'hfff;  // ball
        else if (x >= LX && x < LX + PW && y >= ly && y < ly + PH)            rgb = 12'h0ff;  // left paddle
        else if (x >= RX && x < RX + PW && y >= ry && y < ry + PH)            rgb = 12'hf80;  // right paddle
        else if (x >= HA / 2 - 2 && x < HA / 2 + 2 && vc[4])                  rgb = 12'h555;  // net
        else                                                                  rgb = 12'h013;  // field
    end

    always @(posedge clk) begin
        div <= div + 2'd1;
        if (en) begin
            if (hc == HT - 1) begin hc <= 10'd0; vc <= (vc == VT - 1) ? 10'd0 : vc + 10'd1; end
            else hc <= hc + 10'd1;
            vga_hs <= ~(hc >= HA + HFP && hc < HA + HFP + HSW);   // negative sync pulses
            vga_vs <= ~(vc >= VA + VFP && vc < VA + VFP + VSW);
            {vga_r, vga_g, vga_b} <= (hc < HA && vc < VA) ? rgb : 12'h000;
            if (hc == 0 && vc == VA) begin
                // paddles: the right one follows the ball; the left one too, or BTNU/BTND with SW0 on
                if (by + B / 2 < ry + PH / 2 - 2 && ry > WALL + 5) ry <= ry - 6;
                else if (by + B / 2 > ry + PH / 2 + 2 && ry < VA - WALL - PH - 5) ry <= ry + 6;
                if (sw0) begin
                    if (btnu && ly > WALL + 7) ly <= ly - 8;
                    else if (btnd && ly < VA - WALL - PH - 7) ly <= ly + 8;
                end
                else if (by + B / 2 < ly + PH / 2 - 2 && ly > WALL + 3) ly <= ly - 4;
                else if (by + B / 2 > ly + PH / 2 + 2 && ly < VA - WALL - PH - 3) ly <= ly + 4;
                // ball: the walls
                if (by + dy < WALL) begin by <= WALL; dy <= -dy; end
                else if (by + dy + B > VA - WALL) begin by <= VA - WALL - B; dy <= -dy; end
                else by <= by + dy;
                // ball: the paddles, else a miss (served again from the middle towards the side that missed)
                if (dx < 0 && bx + dx <= LX + PW && bx >= LX + PW && by + B > ly && by < ly + PH) begin bx <= LX + PW; dx <= -dx; end
                else if (dx > 0 && bx + dx + B >= RX && bx + B <= RX && by + B > ry && by < ry + PH) begin bx <= RX - B; dx <= -dx; end
                else if (bx + dx < 0) begin sr <= sr + 8'd1; bx <= CX; by <= CY; dx <= -DX; end
                else if (bx + dx > HA - B) begin sl <= sl + 8'd1; bx <= CX; by <= CY; dx <= DX; end
                else bx <= bx + dx;
                led <= {sr, sl};
            end
        end
    end
endmodule
