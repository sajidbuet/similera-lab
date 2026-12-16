// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// VGA test picture for the board simulation's monitor (own code, written for SIMILERA's tests and demos).
// MODE 0: 640x480 at 60 Hz, a pixel every 4 clocks of the 100 MHz clock (25 MHz).
// MODE 1: 800x600 at 60 Hz, a pixel on 2 of every 5 clocks (40 MHz on average; pixels of 20 and 30 ns).
// The picture: a white border one pixel wide; eight colour bars in the top half (white, yellow, cyan, green, magenta, red, blue, black); in
// the bottom half, on dark grey, a 64x64 box that moves 4 pixels to the right each frame. SW0 turns the box from orange to cyan; while BTNC is
// held the box stays where it is. The outputs are registered: the colour and the sync lines are one pixel late together.
module vga_demo #(parameter MODE = 0) (
    input  wire       clk,
    input  wire       sw0,
    input  wire       btnc,
    output reg  [3:0] vga_r,
    output reg  [3:0] vga_g,
    output reg  [3:0] vga_b,
    output reg        vga_hs,
    output reg        vga_vs
);
    localparam HA = MODE ? 800 : 640, HFP = MODE ? 40 : 16, HSW = MODE ? 128 : 96, HBP = MODE ? 88 : 48;
    localparam VA = MODE ? 600 : 480, VFP = MODE ? 1 : 10, VSW = MODE ? 4 : 2, VBP = MODE ? 23 : 33;
    localparam HT = HA + HFP + HSW + HBP, VT = VA + VFP + VSW + VBP;
    localparam POL = MODE ? 1'b1 : 1'b0;   // sync pulse level: 800x600 positive, 640x480 negative
    localparam BAR = HA / 8, BOX = 64;

    reg [2:0]  div = 3'd0;
    reg [10:0] hc = 11'd0, vc = 11'd0;
    reg [10:0] box = 11'd0;
    wire en = MODE ? (div == 3'd0 || div == 3'd2) : (div == 3'd0);

    // the colour of pixel (x, y)
    function [11:0] pixel(input [10:0] x, input [10:0] y);
        reg [2:0] k;
        begin
            k = x / BAR;
            if (x == 0 || x == HA - 1 || y == 0 || y == VA - 1) pixel = 12'hfff;
            else if (y < VA / 2) case (k)
                3'd0: pixel = 12'hfff; 3'd1: pixel = 12'hff0; 3'd2: pixel = 12'h0ff; 3'd3: pixel = 12'h0f0;
                3'd4: pixel = 12'hf0f; 3'd5: pixel = 12'hf00; 3'd6: pixel = 12'h00f; default: pixel = 12'h000;
            endcase
            else if (x >= box && x < box + BOX && y >= VA * 3 / 4 - BOX / 2 && y < VA * 3 / 4 + BOX / 2) pixel = sw0 ? 12'h0cc : 12'hf80;
            else pixel = 12'h222;
        end
    endfunction

    always @(posedge clk) begin
        div <= (div == (MODE ? 3'd4 : 3'd3)) ? 3'd0 : div + 3'd1;
        if (en) begin
            if (hc == HT - 1) begin
                hc <= 11'd0;
                vc <= (vc == VT - 1) ? 11'd0 : vc + 11'd1;
            end else hc <= hc + 11'd1;
            vga_hs <= (hc >= HA + HFP && hc < HA + HFP + HSW) ? POL : ~POL;
            vga_vs <= (vc >= VA + VFP && vc < VA + VFP + VSW) ? POL : ~POL;
            {vga_r, vga_g, vga_b} <= (hc < HA && vc < VA) ? pixel(hc, vc) : 12'h000;
            if (hc == 0 && vc == VA && !btnc) box <= (box + 4 + BOX >= HA) ? 11'd0 : box + 11'd4;
        end
    end
endmodule
