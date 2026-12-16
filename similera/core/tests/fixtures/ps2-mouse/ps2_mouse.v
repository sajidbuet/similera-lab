// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// A PS/2 host for a mouse on the board's USB port (own code, written for SIMILERA's tests and demos, report 72). After the mouse's AA 00 (or
// 3 ms) it sends FF (reset: FA, AA, 00), F3 C8, F3 64, F3 50 (the wheel request), F2 (read ID), E8 03, F3 28 (40 reports per second) and F4
// (enable), each waiting for FA (FE: the byte again). Then it reads packets of 3 bytes, or 4 when the ID was 03, and adds dX and dY to two
// counters. 7-segment digits 3..2: X, 1..0: Y (low bytes); LD2..LD0 the buttons (middle, right, left); LD3 reporting; LD7..LD4 the wheel
// counter; LD15..LD8 the ID. Both lines are open drain and need the pull-ups of the XDC.
module ps2_mouse (
  input  wire        clk,       // 100 MHz
  inout  wire        ps2_clk,
  inout  wire        ps2_data,
  output wire [15:0] led,
  output wire [6:0]  seg,       // a..g, low active
  output wire        dp,
  output wire [7:0]  an         // low active
);
  // the lines, open drain, and their synchronised levels
  reg clk_lo = 1'b0, dat_lo = 1'b0;
  assign ps2_clk  = clk_lo ? 1'b0 : 1'bz;
  assign ps2_data = dat_lo ? 1'b0 : 1'bz;
  reg [2:0] cs = 3'b111, ds = 3'b111;
  always @(posedge clk) begin cs <= {cs[1:0], ps2_clk}; ds <= {ds[1:0], ps2_data}; end
  wire fall = cs[2] & ~cs[1];
  wire dat = ds[1];

  // the commands, in order
  function [7:0] cmd(input [3:0] i);
    case (i)
      4'd0: cmd = 8'hFF; 4'd1: cmd = 8'hF3; 4'd2: cmd = 8'hC8; 4'd3: cmd = 8'hF3; 4'd4: cmd = 8'h64; 4'd5: cmd = 8'hF3; 4'd6: cmd = 8'h50;
      4'd7: cmd = 8'hF2; 4'd8: cmd = 8'hE8; 4'd9: cmd = 8'h03; 4'd10: cmd = 8'hF3; 4'd11: cmd = 8'h28; default: cmd = 8'hF4;
    endcase
  endfunction
  localparam [3:0] LAST = 4'd12;

  // sending: inhibit, request to send, ten bits on the mouse's falling edges, its acknowledge on the eleventh
  localparam [2:0] S_BOOT = 3'd0, S_INH = 3'd1, S_BITS = 3'd2, S_WAIT = 3'd3, S_MORE = 3'd4, S_RUN = 3'd5;
  reg [2:0] st = S_BOOT;
  reg [18:0] t = 19'd0;
  reg [3:0] k = 4'd0, ci = 4'd0;
  reg [1:0] more = 2'd0;          // answer bytes still to come after FA (FF: AA 00, F2: the ID)
  wire [7:0] tx = cmd(ci);
  wire rx_on = (st != S_INH) && (st != S_BITS);

  // receiving: eleven bits sampled on the falling edges; a gap of 200 us starts a new word
  reg [10:0] fr = 11'd0;
  reg [3:0] n = 4'd0;
  reg [14:0] gap = 15'd0;
  reg got = 1'b0;                 // a whole byte came in this clock
  reg [7:0] got_b = 8'h00, last = 8'h00;

  // what the mouse reported
  reg [7:0] id = 8'h00, s0 = 8'h00, dxb = 8'h00, dyb = 8'h00;
  reg [15:0] x = 16'd0, y = 16'd0;
  reg [3:0] z = 4'd0;
  reg [2:0] btn = 3'd0;
  reg [1:0] p = 2'd0;              // the byte of the packet that comes next

  always @(posedge clk) begin
    got <= 1'b0;
    if (!rx_on) begin n <= 4'd0; gap <= 15'd0; end
    else if (fall) begin
      gap <= 15'd0;
      fr[n] <= dat;
      if (n == 4'd10) begin
        n <= 4'd0;
        if (!fr[0] && dat && (^fr[9:1])) begin got <= 1'b1; got_b <= fr[8:1]; end
      end else n <= n + 4'd1;
    end else if (n != 4'd0) begin
      if (gap == 15'd20000) n <= 4'd0; else gap <= gap + 15'd1;
    end
    if (got) last <= got_b;

    case (st)
      S_BOOT: begin
        t <= t + 19'd1;
        if ((got && got_b == 8'h00 && last == 8'hAA) || t == 19'd300000) begin st <= S_INH; t <= 19'd0; ci <= 4'd0; end
      end
      S_INH: begin
        clk_lo <= 1'b1; t <= t + 19'd1;
        if (t == 19'd11000) dat_lo <= 1'b1;                       // the start bit, 110 us into the inhibit
        if (t == 19'd12000) begin clk_lo <= 1'b0; st <= S_BITS; k <= 4'd0; end
      end
      S_BITS: if (fall) begin
        k <= k + 4'd1;
        if (k < 4'd8) dat_lo <= ~tx[k[2:0]];
        else if (k == 4'd8) dat_lo <= ^tx;                          // odd parity: the line is low when the byte has an odd count of ones
        else if (k == 4'd9) dat_lo <= 1'b0;                         // the stop bit: release
        else st <= S_WAIT;                                          // the eleventh edge: the mouse's acknowledge
      end
      S_WAIT: if (got) begin
        if (got_b == 8'hFA) begin
          more <= (ci == 4'd0) ? 2'd2 : (ci == 4'd7) ? 2'd1 : 2'd0;
          st <= ((ci == 4'd0) || (ci == 4'd7)) ? S_MORE : (ci == LAST) ? S_RUN : S_INH;
          if (ci != LAST && ci != 4'd0 && ci != 4'd7) ci <= ci + 4'd1;
          t <= 19'd0;
        end else if (got_b == 8'hFE) begin st <= S_INH; t <= 19'd0; end
      end
      S_MORE: if (got) begin
        if (ci == 4'd7) id <= got_b;
        if (more == 2'd1) begin st <= S_INH; ci <= ci + 4'd1; t <= 19'd0; end
        more <= more - 2'd1;
      end
      S_RUN: if (got) begin
        // a packet starts with bit 3 set; a byte that does not fit is skipped
        case (p)
          2'd0: if (got_b[3]) begin s0 <= got_b; p <= 2'd1; end
          2'd1: begin dxb <= got_b; p <= 2'd2; end
          2'd2: begin
            dyb <= got_b; btn <= {s0[2], s0[1], s0[0]};
            if (id == 8'h03) p <= 2'd3;
            else begin p <= 2'd0; x <= x + {{8{s0[4]}}, dxb}; y <= y + {{8{s0[5]}}, got_b}; end
          end
          default: begin
            p <= 2'd0; x <= x + {{8{s0[4]}}, dxb}; y <= y + {{8{s0[5]}}, dyb}; z <= z + got_b[3:0];
          end
        endcase
      end
      default: st <= S_BOOT;
    endcase
  end

  assign led = {id, z, (st == S_RUN), btn};

  // the display: digits 3..0, about 160 us each
  reg [15:0] r = 16'd0;
  always @(posedge clk) r <= r + 16'd1;
  wire [1:0] dig = r[15:14];
  reg [3:0] h;
  always @* case (dig) 2'd0: h = y[3:0]; 2'd1: h = y[7:4]; 2'd2: h = x[3:0]; default: h = x[7:4]; endcase
  reg [6:0] g;                   // gfedcba, high active
  always @* case (h)
    4'h0: g = 7'b0111111; 4'h1: g = 7'b0000110; 4'h2: g = 7'b1011011; 4'h3: g = 7'b1001111;
    4'h4: g = 7'b1100110; 4'h5: g = 7'b1101101; 4'h6: g = 7'b1111101; 4'h7: g = 7'b0000111;
    4'h8: g = 7'b1111111; 4'h9: g = 7'b1101111; 4'hA: g = 7'b1110111; 4'hB: g = 7'b1111100;
    4'hC: g = 7'b0111001; 4'hD: g = 7'b1011110; 4'hE: g = 7'b1111001; default: g = 7'b1110001;
  endcase
  assign seg = ~g;
  assign dp = 1'b1;
  assign an = ~(8'd1 << dig);
endmodule
