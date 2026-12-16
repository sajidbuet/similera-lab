// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Paddle-and-ball game on VGA, written for a fast board simulation (own code, for SIMILERA's demos and tests).
//
// The game is 320x240 game pixels. Only the video timing differs between the board and the simulation:
// - on the board (SIM = 0): 640x480 at 60 Hz, a pixel every 4 clocks of the 100 MHz clock, each game pixel drawn as 2x2 screen pixels;
// - in SIMILERA's board simulation (SIM = 1): the 320x240 simulation mode, a pixel every clock and short blanking (360 x 250 clocks a frame
//   instead of 800 x 525 x 4), so a frame costs about 19 times fewer clock cycles to simulate. No monitor takes this timing: it is for the
//   simulator only.
// SIM is 1 by default when SIMILERA's board simulator compiles the design (it defines SIMILERA_BOARD_SIM), 0 otherwise (synthesis, other
// simulators). Override SIM = 0 in the board simulator to check the board's timing.
//
// A ball bounces between grey walls at the top and bottom; a cyan paddle on the left and an orange paddle on the right send it back. The
// right paddle follows the ball; the left one does too (a little slower, so it sometimes misses) unless SW0 is on: then BTNU and BTND move
// it. A missed ball scores for the other side and is served again from the middle. The scores are on the LEDs: LD7..LD0 the left side's,
// LD15..LD8 the right side's. The game moves once per frame, after the visible part, so a frame never shows half a move. The outputs are
// registered: the colour and the sync lines are one pixel late together.
`ifdef SIMILERA_BOARD_SIM
`define VGA_PADDLE320_SIM 1
`else
`define VGA_PADDLE320_SIM 0
`endif
module vga_paddle320 #(parameter integer SIM = `VGA_PADDLE320_SIM, parameter integer DX = 5, parameter integer DY = 3) (
    input  wire        clk,
    input  wire        sw0,
    input  wire        btnu,
    input  wire        btnd,
    output reg  [15:0] led = 16'd0,
    output reg  [3:0]  vga_r = 4'd0,
    output reg  [3:0]  vga_g = 4'd0,
    output reg  [3:0]  vga_b = 4'd0,
    output reg         vga_hs = 1'b1,
    output reg         vga_vs = 1'b1
);
    // video timing (screen pixels and lines): the board's 640x480 at 60 Hz, or the 320x240 simulation mode
    localparam integer HA = SIM ? 320 : 640, HFP = SIM ? 8 : 16, HSW = SIM ? 16 : 96, HBP = SIM ? 16 : 48, HT = HA + HFP + HSW + HBP;
    localparam integer VA = SIM ? 240 : 480, VFP = SIM ? 2 : 10, VSW = 2, VBP = SIM ? 6 : 33, VT = VA + VFP + VSW + VBP;
    localparam integer SH = SIM ? 0 : 1;   // a game pixel is 2^SH x 2^SH screen pixels
    // the game (game pixels)
    localparam integer W = 320, H = 240;
    localparam integer WALL = 4, PW = 4, PH = 32, B = 4, LX = 12, RX = 304, CX = (W - B) / 2, CY = (H - B) / 2;

    reg [1:0] div = 2'd0;                                    // clocks per pixel: 4 on the board, 1 in the simulation mode
    wire en = SIM ? 1'b1 : (div == 2'd0);
    reg [9:0] hc = 10'd0, vc = 10'd0;
    reg signed [10:0] bx = CX, by = CY, dx = DX, dy = DY;    // ball (top-left corner) and its move per frame
    reg signed [10:0] ly = (H - PH) / 2, ry = (H - PH) / 2;  // paddles (top)
    reg [7:0] sl = 8'd0, sr = 8'd0;                          // scores
    wire [9:0] gx10 = hc >> SH, gy10 = vc >> SH;
    wire signed [10:0] x = {1'b0, gx10}, y = {1'b0, gy10};

    // the colour at the current game pixel
    reg [11:0] rgb;
    always @(*) begin
        if (y < WALL || y >= H - WALL)                                         rgb = 12'h888;  // walls
        else if (x >= bx && x < bx + B && y >= by && y < by + B)               rgb = 12'hfff;  // ball
        else if (x >= LX && x < LX + PW && y >= ly && y < ly + PH)             rgb = 12'h0ff;  // left paddle
        else if (x >= RX && x < RX + PW && y >= ry && y < ry + PH)             rgb = 12'hf80;  // right paddle
        else if (x >= W / 2 - 1 && x < W / 2 + 1 && gy10[3])                   rgb = 12'h555;  // net
        else                                                                   rgb = 12'h013;  // field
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
                if (by + B / 2 < ry + PH / 2 - 1 && ry > WALL + 2) ry <= ry - 3;
                else if (by + B / 2 > ry + PH / 2 + 1 && ry < H - WALL - PH - 2) ry <= ry + 3;
                if (sw0) begin
                    if (btnu && ly > WALL + 3) ly <= ly - 4;
                    else if (btnd && ly < H - WALL - PH - 3) ly <= ly + 4;
                end
                else if (by + B / 2 < ly + PH / 2 - 1 && ly > WALL + 1) ly <= ly - 2;
                else if (by + B / 2 > ly + PH / 2 + 1 && ly < H - WALL - PH - 1) ly <= ly + 2;
                // ball: the walls
                if (by + dy < WALL) begin by <= WALL; dy <= -dy; end
                else if (by + dy + B > H - WALL) begin by <= H - WALL - B; dy <= -dy; end
                else by <= by + dy;
                // ball: the paddles, else a miss (served again from the middle towards the side that missed)
                if (dx < 0 && bx + dx <= LX + PW && bx >= LX + PW && by + B > ly && by < ly + PH) begin bx <= LX + PW; dx <= -dx; end
                else if (dx > 0 && bx + dx + B >= RX && bx + B <= RX && by + B > ry && by < ry + PH) begin bx <= RX - B; dx <= -dx; end
                else if (bx + dx < 0) begin sr <= sr + 8'd1; bx <= CX; by <= CY; dx <= -DX; end
                else if (bx + dx > W - B) begin sl <= sl + 8'd1; bx <= CX; by <= CY; dx <= DX; end
                else bx <= bx + dx;
                led <= {sr, sl};
            end
        end
    end
endmodule
