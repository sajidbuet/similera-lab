// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// A PS/2 host for the board's USB keyboard (own code, written for SIMILERA's tests and demos, report 62). It receives scan codes and shows the
// last two bytes on the 7-segment digits 3..0 (the newest on digits 1..0); LD0 is lit while the last key code was a make code. On BTNC it
// holds the clock low 120 us, sends ED (set the lock LEDs), waits for FA, sends 04 (Caps Lock) and waits for FA again; FE makes it send the
// byte again. Both lines are open drain and need the pull-ups of the XDC.
module ps2_keys (
  input  wire       clk,       // 100 MHz
  input  wire       btnc,
  inout  wire       ps2_clk,
  inout  wire       ps2_data,
  output reg        led0 = 1'b0,
  output wire [6:0] seg,       // a..g, low active
  output wire       dp,
  output wire [7:0] an         // low active
);
  // the lines, open drain, and their synchronised levels
  reg clk_lo = 1'b0, dat_lo = 1'b0;
  assign ps2_clk  = clk_lo ? 1'b0 : 1'bz;
  assign ps2_data = dat_lo ? 1'b0 : 1'bz;
  reg [2:0] cs = 3'b111, ds = 3'b111, bs = 3'b000;
  always @(posedge clk) begin cs <= {cs[1:0], ps2_clk}; ds <= {ds[1:0], ps2_data}; bs <= {bs[1:0], btnc}; end
  wire fall = cs[2] & ~cs[1];
  wire dat = ds[1];
  wire press = ~bs[2] & bs[1];

  // sending: inhibit, request to send, ten bits on the keyboard's falling edges, its acknowledge on the eleventh
  localparam [1:0] S_IDLE = 2'd0, S_INH = 2'd1, S_BITS = 2'd2, S_WAIT = 2'd3;
  reg [1:0] st = S_IDLE;
  reg [13:0] t = 14'd0;
  reg [3:0] k = 4'd0;
  reg [7:0] tx = 8'h00;
  reg step = 1'b0;               // 0: ED is being sent, 1: the LED byte
  wire rx_on = (st == S_IDLE) || (st == S_WAIT);

  // receiving: eleven bits sampled on the falling edges; a gap of 200 us starts a new word
  reg [10:0] fr = 11'd0;
  reg [3:0] n = 4'd0;
  reg [14:0] gap = 15'd0;
  reg [7:0] b0 = 8'h00, b1 = 8'h00;
  reg brk = 1'b0;
  reg got = 1'b0;                // a whole byte came in this clock
  reg [7:0] got_b = 8'h00;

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

    if (got) begin
      b1 <= b0; b0 <= got_b;
      case (got_b)
        8'hF0: brk <= 1'b1;
        8'hE0, 8'hFA, 8'hAA, 8'hFE, 8'hEE: ;
        default: begin led0 <= ~brk; brk <= 1'b0; end
      endcase
    end

    case (st)
      S_IDLE: if (press) begin tx <= 8'hED; step <= 1'b0; st <= S_INH; t <= 14'd0; end
      S_INH: begin
        clk_lo <= 1'b1; t <= t + 14'd1;
        if (t == 14'd11000) dat_lo <= 1'b1;                       // the start bit, 110 us into the inhibit
        if (t == 14'd12000) begin clk_lo <= 1'b0; st <= S_BITS; k <= 4'd0; end
      end
      S_BITS: if (fall) begin
        k <= k + 4'd1;
        if (k < 4'd8) dat_lo <= ~tx[k[2:0]];
        else if (k == 4'd8) dat_lo <= ^tx;                          // odd parity: the line is low when the byte has an odd count of ones
        else if (k == 4'd9) dat_lo <= 1'b0;                         // the stop bit: release
        else st <= S_WAIT;                                          // the eleventh edge: the keyboard's acknowledge
      end
      S_WAIT: if (got) begin
        if (got_b == 8'hFA && !step) begin tx <= 8'h04; step <= 1'b1; st <= S_INH; t <= 14'd0; end
        else if (got_b == 8'hFA) st <= S_IDLE;
        else if (got_b == 8'hFE) begin st <= S_INH; t <= 14'd0; end
      end
    endcase
  end

  // the display: digits 3..0, about 160 us each
  reg [15:0] r = 16'd0;
  always @(posedge clk) r <= r + 16'd1;
  wire [1:0] dig = r[15:14];
  reg [3:0] h;
  always @* case (dig) 2'd0: h = b0[3:0]; 2'd1: h = b0[7:4]; 2'd2: h = b1[3:0]; default: h = b1[7:4]; endcase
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
