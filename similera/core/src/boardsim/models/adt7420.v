// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Temperature sensor (ADT7420-like) on I2C, own behavioural model for the board simulation. Address 0x4B, pointer register, temperature MSB/LSB
// at 0x00/0x01 (13 bits in bits 15:3, 1/16 degree C; 16 bits of 1/128 degree C with configuration bit 7), status 0x02 (always ready), configuration
// 0x03, ID 0x0B = 0xCB. The pointer moves on after each byte read. Not modelled: limits, interrupt and CT outputs, conversion timing, one-shot.
module similera_adt7420 #(parameter [6:0] ADDR = 7'h4B, parameter integer T0 = 3200) (input wire scl, inout wire sda);
  integer t16 = T0;
  reg [7:0] ptr = 8'h00, cfg = 8'h00, sh = 8'h00, out = 8'h00;
  reg sda_lo = 1'b0, ack = 1'b0, mack = 1'b0;
  integer b = 0, frame = 0, nw = 0;
  assign sda = sda_lo ? 1'b0 : 1'bz;
  function [7:0] rd; input [7:0] a; reg [15:0] v; begin
    v = cfg[7] ? t16[15:0] : (t16[15:0] & 16'hFFF8);
    case (a) 8'h00: rd = v[15:8]; 8'h01: rd = v[7:0]; 8'h02: rd = 8'h00; 8'h03: rd = cfg; 8'h0B: rd = 8'hCB; default: rd = 8'h00; endcase
  end endfunction
  always @(negedge sda) if (scl === 1'b1) begin frame = 1; b = 0; nw = 0; sda_lo = 1'b0; end
  always @(posedge sda) if (scl === 1'b1) begin frame = 0; sda_lo = 1'b0; end
  always @(posedge scl) if (frame != 0) begin
    if (b < 8) begin
      sh = {sh[6:0], (sda === 1'b0) ? 1'b0 : 1'b1};
      if (b == 7 && frame == 1) ack = (sh[7:1] == ADDR);
      if (b == 7 && frame == 2) begin
        ack = 1'b1;
        if (nw == 0) ptr = sh; else begin if (ptr == 8'h03) cfg = sh; ptr = ptr + 8'd1; end
        nw = nw + 1;
      end
      b = b + 1;
    end else begin
      if (frame == 3) mack = (sda === 1'b0);
      b = 0;
      if (frame == 1) begin if (!ack) frame = 0; else if (sh[0]) begin frame = 3; out = rd(ptr); end else frame = 2; end
      else if (frame == 3) begin if (mack) begin ptr = ptr + 8'd1; out = rd(ptr); end else frame = 0; end
    end
  end
  always @(negedge scl) begin
    if (frame == 0) sda_lo = 1'b0;
    else if (b == 8) sda_lo = (frame == 1 || frame == 2) ? ack : 1'b0;
    else if (frame == 3) sda_lo = ~out[7 - b];
    else sda_lo = 1'b0;
  end
endmodule
