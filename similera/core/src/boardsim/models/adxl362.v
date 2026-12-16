// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Accelerometer (ADXL362-like) on SPI mode 0, own behavioural model for the board simulation. Commands 0x0A write and 0x0B read, the address moves
// on after each byte; DEVID 0x00-0x02 = AD 1D F2, REVID 0x03, XDATA/YDATA/ZDATA 0x08-0x0A (8 most significant bits), STATUS 0x0B (bit 0 = data
// ready while measuring), XDATA_L..ZDATA_H 0x0E-0x13 (12 bits, two's complement, sign-extended), FILTER_CTL 0x2C (bits 7:6 range: 2, 4, 8 g),
// POWER_CTL 0x2D (bits 1:0 = 10: measure; otherwise the data reads 0), soft reset 0x1F <- 0x52. 1 mg per LSB at 2 g. Not modelled: FIFO,
// activity detection, interrupts, the internal temperature, noise, the output data rate.
module similera_adxl362 #(parameter integer GX0 = 0, parameter integer GY0 = 0, parameter integer GZ0 = 1000) (input wire sclk, input wire mosi, input wire csn, output wire miso);
  integer gx = GX0, gy = GY0, gz = GZ0;
  reg [7:0] filter_ctl = 8'h13, power_ctl = 8'h00;
  reg [7:0] cmd = 8'h00, addr = 8'h00, sh_in = 8'h00, sh_out = 8'h00;
  integer nbit = 0, nbyte = 0;
  reg miso_r = 1'b0;
  assign miso = (csn === 1'b0) ? miso_r : 1'bz;
  function [11:0] code; input integer mg; integer v; begin
    v = (power_ctl[1:0] == 2'b10) ? mg / ((filter_ctl[7:6] == 2'b00) ? 1 : (filter_ctl[7:6] == 2'b01) ? 2 : 4) : 0;
    if (v > 2047) v = 2047;
    if (v < -2048) v = -2048;
    code = v[11:0];
  end endfunction
  function [7:0] rd; input [7:0] a; reg [11:0] x, y, z; begin
    x = code(gx); y = code(gy); z = code(gz);
    case (a)
      8'h00: rd = 8'hAD; 8'h01: rd = 8'h1D; 8'h02: rd = 8'hF2; 8'h03: rd = 8'h01;
      8'h08: rd = x[11:4]; 8'h09: rd = y[11:4]; 8'h0A: rd = z[11:4];
      8'h0B: rd = {7'b0, power_ctl[1:0] == 2'b10};
      8'h0E: rd = x[7:0]; 8'h0F: rd = {{4{x[11]}}, x[11:8]};
      8'h10: rd = y[7:0]; 8'h11: rd = {{4{y[11]}}, y[11:8]};
      8'h12: rd = z[7:0]; 8'h13: rd = {{4{z[11]}}, z[11:8]};
      8'h2C: rd = filter_ctl; 8'h2D: rd = power_ctl;
      default: rd = 8'h00;
    endcase
  end endfunction
  always @(negedge csn) begin nbit = 0; nbyte = 0; cmd = 8'h00; end
  always @(posedge sclk) if (csn === 1'b0) begin
    sh_in = {sh_in[6:0], (mosi === 1'b1)};
    nbit = nbit + 1;
    if (nbit == 8) begin
      nbit = 0;
      if (nbyte == 0) cmd = sh_in;
      else if (nbyte == 1) begin addr = sh_in; sh_out = rd(addr); end
      else if (cmd == 8'h0A) begin
        if (addr == 8'h2C) filter_ctl = sh_in;
        else if (addr == 8'h2D) power_ctl = sh_in;
        else if (addr == 8'h1F && sh_in == 8'h52) begin filter_ctl = 8'h13; power_ctl = 8'h00; end
        addr = addr + 8'd1;
      end else begin addr = addr + 8'd1; sh_out = rd(addr); end
      nbyte = nbyte + 1;
    end
  end
  always @(negedge sclk) if (csn === 1'b0 && cmd == 8'h0B && nbyte >= 2) begin miso_r = sh_out[7]; sh_out = {sh_out[6:0], 1'b0}; end
endmodule
