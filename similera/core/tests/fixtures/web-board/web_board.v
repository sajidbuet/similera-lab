// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web's board simulation fixture (author 2026-12-23): only the parts the browser simulates. The LEDs show the switches XOR a
// press counter; BTNC adds 1, BTNU adds 16, BTND clears, BTNL and BTNR rotate the counter, CPU RESET (low) clears it. The seven-segment
// display shows the switches in hex on digits 7..4 and the counter on digits 3..0, the decimal point of digit 4 on. One digit is lit at a
// time for 2^SCAN_BITS clock cycles (17: about 1.3 ms per digit at 100 MHz; a smaller value only for a short simulation).
module web_board #(
    parameter integer SCAN_BITS = 17
) (
    input  wire        clk,
    input  wire        cpu_resetn,
    input  wire [15:0] sw,
    input  wire        btnc, input wire btnu, input wire btnd, input wire btnl, input wire btnr,
    output reg  [15:0] led,
    output reg  [6:0]  seg,
    output reg         dp,
    output reg  [7:0]  an
);
    reg [15:0] count = 16'h0000;
    reg [4:0]  prev  = 5'b00000;
    wire [4:0] now   = {btnc, btnu, btnd, btnl, btnr};
    wire [4:0] rise  = now & ~prev;
    initial led = 16'h0000;
    always @(posedge clk) begin
        prev <= now;
        if (!cpu_resetn)  count <= 16'h0000;
        else if (rise[4]) count <= count + 16'h0001;
        else if (rise[3]) count <= count + 16'h0010;
        else if (rise[2]) count <= 16'h0000;
        else if (rise[1]) count <= {count[14:0], count[15]};
        else if (rise[0]) count <= {count[0], count[15:1]};
        led <= sw ^ count;
    end

    reg [SCAN_BITS+2:0] scan = 0;
    always @(posedge clk) scan <= scan + 1'b1;
    wire [2:0]  d    = scan[SCAN_BITS+2:SCAN_BITS];
    wire [31:0] word = {sw, count};
    wire [3:0]  nib  = word[{d, 2'b00} +: 4];
    // active low, seg[0] = CA (segment a) .. seg[6] = CG (segment g)
    always @* begin
        an = ~(8'b0000_0001 << d);
        dp = ~(d == 3'd4);
        case (nib)
            4'h0: seg = 7'b1000000; 4'h1: seg = 7'b1111001; 4'h2: seg = 7'b0100100; 4'h3: seg = 7'b0110000;
            4'h4: seg = 7'b0011001; 4'h5: seg = 7'b0010010; 4'h6: seg = 7'b0000010; 4'h7: seg = 7'b1111000;
            4'h8: seg = 7'b0000000; 4'h9: seg = 7'b0010000; 4'hA: seg = 7'b0001000; 4'hB: seg = 7'b0000011;
            4'hC: seg = 7'b1000110; 4'hD: seg = 7'b0100001; 4'hE: seg = 7'b0000110; default: seg = 7'b0001110;
        endcase
    end
endmodule
