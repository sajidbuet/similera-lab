// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// dm_dec: the decimal digits of N values without dividers (own code, for SIMILERA's sample projects).
//
// Writing `v / 10`, `v % 10`, `v / 100` ... in a design is easy, but a synthesis tool builds each of them as a full divider. The first
// board build of these samples spent several times the whole chip's logic on such dividers. This module needs one small converter instead:
// binary to BCD by "double dabble" (shift-and-add-3). For each of the 17 bits of a value, from the top bit down: every BCD digit of 5 or
// more gets 3 added, then the digits shift left by one bit and take in the value's next bit. After 17 steps the six 4-bit digits hold the
// value in decimal (up to 131 071).
//
// The converter takes the values in turn, one step a clock: a value needs 18 clocks (one to load, 17 to shift), so with N values each
// value's digits are refreshed every 18 * N clocks (3.2 us for N = 18 at 100 MHz) and are at most that old. The designs read the digits
// once a frame or once a demo second, so the delay never shows.
//
// vals: value i in bits 17*i +: 17 (unsigned; give a signed value's magnitude and show its sign yourself).
// bcd:  value i's digits in bits 24*i +: 24, the ones in the low four bits (digit d of value i: bcd[24*i + 4*d +: 4]).
module dm_dec #(parameter integer N = 4) (input wire clk, input wire [17*N-1:0] vals, output reg [24*N-1:0] bcd = {24*N{1'b0}});
  reg [7:0] i = 8'd0;                                  // the value being converted
  reg [4:0] n = 5'd0;                                  // steps left: 17 .. 1 (0: load value i)
  reg [16:0] sh = 17'd0;                               // the bits of value i not yet taken in, the next one at the top
  reg [23:0] acc = 24'd0;                              // the six BCD digits so far
  reg [23:0] adj;                                      // acc with the add-3 step (a temporary of this clock)
  integer k;
  always @(posedge clk) begin
    if (n == 5'd0) begin sh <= vals[17 * i +: 17]; acc <= 24'd0; n <= 5'd17; end
    else begin
      adj = acc;
      for (k = 0; k < 6; k = k + 1) if (adj[4 * k +: 4] >= 4'd5) adj[4 * k +: 4] = adj[4 * k +: 4] + 4'd3;
      acc <= {adj[22:0], sh[16]}; sh <= {sh[15:0], 1'b0}; n <= n - 5'd1;
      if (n == 5'd1) begin bcd[24 * i +: 24] <= {adj[22:0], sh[16]}; i <= (i == N - 1) ? 8'd0 : i + 8'd1; end
    end
  end
endmodule