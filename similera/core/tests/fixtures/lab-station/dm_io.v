// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// dm_io: small blocks for the Nexys A7's parts (own code, for SIMILERA's demos and tests, report 69; the SPI, I2C and microphone parts
// follow sensor-demo, the XADC part xadc-demo, the PS/2 receiver ps2-keys, the serial line uart-hi).
//   dm_sensors  accelerometer (ADXL362, SPI) and temperature sensor (ADT7420, I2C)
//   dm_xadc     the FPGA's XADC: die temperature and the analog input VAUX3
//   dm_pdm      microphone level (PDM)
//   dm_ps2rx    PS/2 keyboard receiver
//   dm_uart_tx  serial line transmitter
//   dm_seg7     eight-digit 7-segment display scan
// Every block runs on the clock `clk`; the rates given below are for 100 MHz with the default parameters. The top modules run `clk` at
// 100 MHz in board simulation and at 25 MHz on the board, and set the dividers (SPI_DIV, I2C_DIV, MIC_DIV, GAP, CLKS_PER_BIT, SCAN_BITS) for it.
// This copy is the Lab station's: dm_pdm has a `pos` output (the sound's sign) that the Logo breaker's copy has not; the rest is the same.

// ---------------------------------------------------------------------------------------------------------------- accelerometer and temperature
// ADXL362 over SPI (mode 0, SCLK = clk / (2 * SPI_DIV)): POWER_CTL (2Dh) <- 02h at start-up, then XDATA, YDATA, ZDATA (08h..0Ah, 8 bits, 64 counts
// = 1 g) on each `poll_acc`. ADT7420 over I2C (SCL = clk / (4 * I2C_DIV), address 4Bh): the temperature register (13-bit mode, 1/16 degree C per
// step, `traw` = the register's 16 bits) on each `poll_tmp`; `tok` is low after a missing acknowledge. A request waits while the other bus is busy.
// Pins: ACL_SCLK, ACL_MOSI, ACL_CSN (low-active), ACL_MISO; TMP_SCL, TMP_SDA (SDA is open drain: driven low or released; the XDC adds
// pull-ups). TMP_SCL is driven both ways, so a device that holds SCL low (clock stretching) is not supported.
// Timing with the defaults: SCLK = 1 MHz, a 5-byte accelerometer read takes about 40 us; SCL = 100 kHz, a temperature read 0.48 ms.
// Until the first reads: ax = ay = 0, az = 64 (1 g), traw = 0C80h (25.0 degrees C). `acc_n` / `tmp_n` toggle after each read.
module dm_sensors #(parameter integer SPI_DIV = 50, parameter integer I2C_DIV = 250) (
  input  wire clk, input wire poll_acc, input wire poll_tmp,
  output reg ACL_SCLK = 1'b0, output reg ACL_MOSI = 1'b0, output reg ACL_CSN = 1'b1, input wire ACL_MISO,
  output wire TMP_SCL, inout wire TMP_SDA,
  output reg signed [7:0] ax = 8'sd0, output reg signed [7:0] ay = 8'sd0, output reg signed [7:0] az = 8'sd64,
  output reg [15:0] traw = 16'h0C80, output reg tok = 1'b1, output reg acc_n = 1'b0, output reg tmp_n = 1'b0);
  reg [2:0] seq = 3'd0;
  reg [7:0] w = 8'd0;
  reg pa = 1'b0, pt = 1'b0, spi_go = 1'b0, i2c_go = 1'b0;
  reg [39:0] spi_tx = 40'd0;
  reg [5:0] spi_bits = 6'd0;
  wire spi_done, i2c_done, i2c_ok;
  wire [39:0] spi_rx;
  wire [15:0] i2c_rx;
  // seq: 0 wait 100 clocks, then write POWER_CTL = 02h (measurement mode: command 0Ah, address 2Dh); 1 wait for it; 2 idle: a waiting
  // accelerometer read first (command 0Bh from address 08h, three bytes), else a waiting temperature read; 3, 4 wait for the read.
  // pa / pt remember a poll that came while a bus was busy.
  always @(posedge clk) begin
    spi_go <= 1'b0; i2c_go <= 1'b0;
    if (poll_acc) pa <= 1'b1;
    if (poll_tmp) pt <= 1'b1;
    case (seq)
      3'd0: if (w == 8'd100) begin seq <= 3'd1; spi_tx <= {8'h0A, 8'h2D, 8'h02, 16'h0}; spi_bits <= 6'd24; spi_go <= 1'b1; end else w <= w + 8'd1;
      3'd1: if (spi_done) seq <= 3'd2;
      3'd2: if (pa) begin pa <= 1'b0; seq <= 3'd3; spi_tx <= {8'h0B, 8'h08, 24'h0}; spi_bits <= 6'd40; spi_go <= 1'b1; end
            else if (pt) begin pt <= 1'b0; seq <= 3'd4; i2c_go <= 1'b1; end
      3'd3: if (spi_done) begin ax <= spi_rx[23:16]; ay <= spi_rx[15:8]; az <= spi_rx[7:0]; acc_n <= ~acc_n; seq <= 3'd2; end
      3'd4: if (i2c_done) begin tok <= i2c_ok; if (i2c_ok) traw <= i2c_rx; tmp_n <= ~tmp_n; seq <= 3'd2; end
      default: seq <= 3'd0;
    endcase
  end
  // SPI master, mode 0, most significant bit first
  // sp_st: 1 put the first bit on MOSI, 2 the bits (SCLK rises: MISO is read; SCLK falls: the next bit goes out), 3 CS high and `done`.
  // Each SCLK half period is SPI_DIV clocks; spi_bits bits are sent and received (24 for the write, 40 for the read).
  reg [1:0] sp_st = 2'd0;
  reg [15:0] sp_cnt = 16'd0;
  reg [5:0] sp_n = 6'd0;
  reg [39:0] sp_sh = 40'd0, sp_in = 40'd0;
  reg sp_done = 1'b0;
  assign spi_done = sp_done;
  assign spi_rx = sp_in;
  always @(posedge clk) begin
    sp_done <= 1'b0;
    if (sp_st == 2'd0) begin
      if (spi_go) begin sp_st <= 2'd1; sp_cnt <= 16'd0; sp_sh <= spi_tx; sp_n <= 6'd0; ACL_CSN <= 1'b0; ACL_SCLK <= 1'b0; end
    end else if (sp_cnt != SPI_DIV - 1) sp_cnt <= sp_cnt + 16'd1;
    else begin
      sp_cnt <= 16'd0;
      case (sp_st)
        2'd1: begin sp_st <= 2'd2; ACL_MOSI <= sp_sh[39]; end
        2'd2: if (!ACL_SCLK) begin ACL_SCLK <= 1'b1; sp_in <= {sp_in[38:0], ACL_MISO === 1'b1}; end
              else begin
                ACL_SCLK <= 1'b0; sp_sh <= {sp_sh[38:0], 1'b0}; ACL_MOSI <= sp_sh[38]; sp_n <= sp_n + 6'd1;
                if (sp_n == spi_bits - 6'd1) sp_st <= 2'd3;
              end
        default: begin ACL_CSN <= 1'b1; sp_st <= 2'd0; sp_done <= 1'b1; end
      endcase
    end
  end
  // I2C master: write pointer 00h, repeated start, read two bytes (48 slots of four quarter-bit steps)
  // Slots: 0 start, 1..8 address 96h (4Bh, write), 9 acknowledge, 10..17 the pointer 00h, 18 acknowledge, 19 repeated start, 20..27 address
  // 97h (read), 28 acknowledge, 29..36 the first (high) byte, 37 the master's acknowledge, 38..45 the second byte, 46 no acknowledge, 47 stop.
  // Each quarter is I2C_DIV clocks. SCL is high in quarters 1 and 2; SDA changes at quarter boundaries (while SCL is low, except for start
  // and stop) and is read in quarter 2, the middle of SCL's high time. A missing acknowledge in slot 9, 18 or 28 clears `ic_ack`.
  reg [5:0] ic_slot = 6'd0;
  reg [1:0] ic_q = 2'd0;
  reg [15:0] ic_cnt = 16'd0;
  reg ic_busy = 1'b0, ic_done = 1'b0, ic_ack = 1'b1, scl_r = 1'b1, sda_r = 1'b1;
  reg [15:0] ic_in = 16'd0;
  assign i2c_done = ic_done;
  assign i2c_rx = ic_in;
  assign i2c_ok = ic_ack;
  assign TMP_SCL = scl_r;
  assign TMP_SDA = sda_r ? 1'bz : 1'b0;
  localparam [7:0] A_W = 8'h96, A_R = 8'h97;
  function sda_of(input [5:0] s, input [1:0] q);
    begin
      if (s == 6'd0 || s == 6'd19) sda_of = (q < 2'd2);
      else if (s >= 6'd1 && s <= 6'd8) sda_of = A_W[8 - s];
      else if (s >= 6'd10 && s <= 6'd17) sda_of = 1'b0;
      else if (s >= 6'd20 && s <= 6'd27) sda_of = A_R[27 - s];
      else if (s == 6'd37) sda_of = 1'b0;
      else if (s == 6'd47) sda_of = (q >= 2'd2);
      else sda_of = 1'b1;
    end
  endfunction
  always @(posedge clk) begin
    ic_done <= 1'b0;
    if (!ic_busy) begin
      if (i2c_go) begin ic_busy <= 1'b1; ic_slot <= 6'd0; ic_q <= 2'd0; ic_cnt <= 16'd0; ic_ack <= 1'b1; end
    end else if (ic_cnt != I2C_DIV - 1) ic_cnt <= ic_cnt + 16'd1;
    else begin
      ic_cnt <= 16'd0;
      scl_r <= (ic_slot == 6'd47) ? (ic_q != 2'd0) : (ic_q == 2'd1 || ic_q == 2'd2);
      sda_r <= sda_of(ic_slot, ic_q);
      if (ic_q == 2'd2) begin
        if (ic_slot == 6'd9 || ic_slot == 6'd18 || ic_slot == 6'd28) ic_ack <= ic_ack & (TMP_SDA === 1'b0);
        if ((ic_slot >= 6'd29 && ic_slot <= 6'd36) || (ic_slot >= 6'd38 && ic_slot <= 6'd45)) ic_in <= {ic_in[14:0], TMP_SDA !== 1'b0};
      end
      ic_q <= ic_q + 2'd1;
      if (ic_q == 2'd3) begin
        if (ic_slot == 6'd47) begin ic_busy <= 1'b0; ic_done <= 1'b1; scl_r <= 1'b1; sda_r <= 1'b1; end
        ic_slot <= ic_slot + 6'd1;
      end
    end
  end
endmodule

// ---------------------------------------------------------------------------------------------------------------- XADC
// Continuous sequence of the die temperature and VAUX3 (the JXADC1/JXADC7 pair, XA_P[1]/XA_N[1]); the DRP reads 00h and 13h in turn every 256
// clocks. Codes are 12 bits (the DRP's 16 bits >> 4). Die temperature in degrees C = code * 503.975 / 4096 - 273.15 (UG480).
// Settings (UG480): INIT_41 = 210Fh selects the continuous sequence mode, INIT_42 = 0400h divides DCLK by 4 (ADCCLK 25 MHz at 100 MHz, 6.25 MHz at
// 25 MHz; at most 26 MHz allowed), INIT_48 = 0100h puts the temperature and INIT_49 = 0008h puts VAUX3 in the sequence. VAUX3 is unipolar: 0..1 V gives code
// 0..4095. Each register is read every 512 clocks (5.12 us). The dedicated VP/VN pair is not used (tied to 0).
// The top modules tie vp3 / vn3 to 0 when their parameter XADC_EXT is 0 (the board build): the open place-and-route cannot route the XADC's
// analog pins yet, so v3 then reads 0 while the die temperature (an internal channel) still works.
module dm_xadc (input wire clk, input wire vp3, input wire vn3, output reg [11:0] t_code = 12'd0, output reg [11:0] v3 = 12'd0);
  wire [15:0] dout;
  wire drdy;
  reg den = 1'b0;
  reg [6:0] addr = 7'h00;
  reg [7:0] cnt = 8'd0;
  XADC #(.INIT_40(16'h0000), .INIT_41(16'h210F), .INIT_42(16'h0400), .INIT_48(16'h0100), .INIT_49(16'h0008)) xadc_i (
    .DCLK(clk), .DEN(den), .DWE(1'b0), .DADDR(addr), .DI(16'h0000), .DO(dout), .DRDY(drdy), .RESET(1'b0),
    .CONVST(1'b0), .CONVSTCLK(1'b0), .VP(1'b0), .VN(1'b0),
    .VAUXP({12'h000, vp3, 3'b000}), .VAUXN({12'h000, vn3, 3'b000}),
    .ALM(), .OT(), .CHANNEL(), .MUXADDR(), .EOC(), .EOS(), .BUSY(), .JTAGBUSY(), .JTAGLOCKED(), .JTAGMODIFIED());
  // a DRP read: DEN high for one clock, the answer comes with DRDY a few clocks later (addr does not change until clock 255)
  always @(posedge clk) begin
    cnt <= cnt + 8'd1;
    den <= (cnt == 8'd0);
    if (cnt == 8'd255) addr <= (addr == 7'h00) ? 7'h13 : 7'h00;
    if (drdy) begin if (addr == 7'h00) t_code <= dout[15:4]; else v3 <= dout[15:4]; end
  end
endmodule

// ---------------------------------------------------------------------------------------------------------------- microphone level
// M_CLK = clk / (2 * MIC_DIV) (2 MHz at 100 MHz), L/R select low, the bit read on M_CLK's rising edge. The ones of each 128 bits are counted;
// `level` (0..64) is the largest |ones - 64| since the last `frame` pulse, so silence (a 1010 stream) gives 0 and a full-scale tone about 64.
// `on` low stops M_CLK (the level reads 0): the microphone's model then costs the simulation nothing.
// `pos`: the last 128-bit window had at least as many ones as zeros (the sound's sign, for a zero-crossing count; added for the lab station).
// Pins: M_CLK (the microphone's clock), M_DATA (its one-bit PDM output), M_LRSEL (channel select, held low). A window of 128 bits lasts
// 64 us (15 625 windows a second); `level` changes only at `frame` (once a video frame in both samples).
module dm_pdm #(parameter integer MIC_DIV = 25) (input wire clk, input wire on, input wire frame, output reg M_CLK = 1'b0, input wire M_DATA, output wire M_LRSEL,
  output reg [6:0] level = 7'd0, output reg pos = 1'b0);
  assign M_LRSEL = 1'b0;
  reg [15:0] c = 16'd0;
  reg [6:0] n = 7'd0;
  reg [7:0] ones = 8'd0;
  reg [6:0] peak = 7'd0;
  wire [7:0] dev = (ones >= 8'd64) ? ones - 8'd64 : 8'd64 - ones;
  always @(posedge clk) begin
    if (frame) begin level <= peak; peak <= 7'd0; end
    if (!on) begin M_CLK <= 1'b0; c <= 16'd0; end
    else if (c == MIC_DIV - 1) begin
      c <= 16'd0; M_CLK <= ~M_CLK;
      if (!M_CLK) begin
        n <= n + 7'd1;
        if (n == 7'd127) begin
          if (!frame && dev[6:0] > peak) peak <= dev[6:0];
          ones <= {7'd0, M_DATA === 1'b1};
          pos <= ones >= 8'd64;
        end else ones <= ones + {7'd0, M_DATA === 1'b1};
      end
    end else c <= c + 16'd1;
  end
endmodule

// ---------------------------------------------------------------------------------------------------------------- PS/2 keyboard (receive only)
// Eleven bits sampled on the keyboard's falling clock edges; a gap of 200 us starts a new word. `valid` pulses with each scan code byte; `make`
// is low for a byte that follows F0 (a key released). Both lines are left released (inputs with the XDC's pull-ups).
// A word: start bit 0, eight data bits (least significant first), odd parity, stop bit 1; a word with a wrong start, stop or parity bit is
// dropped. The keyboard sends scan code set 2 (its default; the codes in the top modules are of that set). The prefix E0 is dropped, so an
// extended key gives the same code as its plain twin. The FPGA never sends to the keyboard. 200 us = GAP clocks (20 000 at 100 MHz).
module dm_ps2rx #(parameter integer GAP = 20000) (input wire clk, inout wire PS2_CLK, inout wire PS2_DATA, output reg [7:0] code = 8'h00, output reg valid = 1'b0,
  output reg make = 1'b1);
  // Both lines are only read: they are left undriven here, not assigned 1'bz (Yosys resolves a read of a bit that is always assigned z
  // to that constant, and the board build then has no keyboard input; found in the netlist, 2026-12-11).
  reg [2:0] cs = 3'b111, ds = 3'b111;   // the two lines through a three-stage synchroniser (an undriven line reads as 1)
  always @(posedge clk) begin cs <= {cs[1:0], PS2_CLK !== 1'b0}; ds <= {ds[1:0], PS2_DATA !== 1'b0}; end
  wire fall = cs[2] & ~cs[1];
  reg [10:0] fr = 11'd0;
  reg [3:0] n = 4'd0;
  reg [14:0] gap = 15'd0;
  reg brk = 1'b0;
  always @(posedge clk) begin
    valid <= 1'b0;
    if (fall) begin
      gap <= 15'd0; fr[n] <= ds[1];
      if (n == 4'd10) begin
        n <= 4'd0;
        if (!fr[0] && ds[1] && (^fr[9:1])) begin
          if (fr[8:1] == 8'hF0) brk <= 1'b1;
          else if (fr[8:1] != 8'hE0) begin code <= fr[8:1]; make <= ~brk; valid <= 1'b1; brk <= 1'b0; end
        end
      end else n <= n + 4'd1;
    end else if (n != 4'd0) begin
      if (gap == GAP) n <= 4'd0; else gap <= gap + 15'd1;
    end
  end
endmodule

// ---------------------------------------------------------------------------------------------------------------- serial line, transmit
// 8N1, CLKS_PER_BIT clocks a bit (868: 115 200 baud at 100 MHz). `go` with `byte_in` starts a byte when not `busy`.
// The line idles high; a byte is a start bit (0), eight data bits (least significant first) and a stop bit (1): ten bits, 86.8 us at
// 115 200 baud. `busy` rises on the clock after `go`. The board's pin is UART_RXD_OUT (the FPGA's output, the PC's receive line).
module dm_uart_tx #(parameter integer CLKS_PER_BIT = 868) (input wire clk, input wire go, input wire [7:0] byte_in, output wire busy,
  output wire tx);
  reg [9:0] sh = 10'h3ff;
  reg [3:0] left = 4'd0;
  reg [15:0] cnt = 16'd0;
  assign tx = sh[0];
  assign busy = (left != 4'd0);
  always @(posedge clk) begin
    if (left != 4'd0) begin
      if (cnt != 16'd0) cnt <= cnt - 16'd1;
      else begin cnt <= CLKS_PER_BIT - 1; sh <= {1'b1, sh[9:1]}; left <= left - 4'd1; end
    end else if (go) begin sh <= {1'b1, byte_in, 1'b0}; left <= 4'd10; cnt <= CLKS_PER_BIT - 1; end
  end
endmodule

// ---------------------------------------------------------------------------------------------------------------- 7-segment display
// Eight digits, each a 5-bit code (0..9, 10 C, 11 -, 12 blank, 13 E, 14 r, 15 F, 16 L, 17 H, 18 P, 19 o), and a decimal point per digit (dp[i]
// high = on). Digit i is lit for 2^SCAN_BITS clocks in turn. Outputs low-active as on the board (CA..CG, DP, AN).
// Digit 0 (digits[4:0]) is the right-most. With SCAN_BITS = 14 each digit is lit for 16 384 clocks (164 us) and all eight are shown every
// 1.3 ms (about 760 times a second). A digit with no segment and no point to light keeps its anode off.
module dm_seg7 #(parameter integer SCAN_BITS = 14) (input wire clk, input wire [39:0] digits, input wire [7:0] dp,
  output wire [6:0] seg, output wire DP, output wire [7:0] AN);
  reg [SCAN_BITS+2:0] r = 0;
  always @(posedge clk) r <= r + 1'b1;
  wire [2:0] sel = r[SCAN_BITS+2:SCAN_BITS];
  wire [4:0] d = digits[5 * sel +: 5];
  reg [6:0] g;                            // gfedcba, high = on
  always @* case (d)
    5'd0: g = 7'h3f; 5'd1: g = 7'h06; 5'd2: g = 7'h5b; 5'd3: g = 7'h4f; 5'd4: g = 7'h66; 5'd5: g = 7'h6d; 5'd6: g = 7'h7d; 5'd7: g = 7'h07;
    5'd8: g = 7'h7f; 5'd9: g = 7'h6f; 5'd10: g = 7'h39; 5'd11: g = 7'h40; 5'd13: g = 7'h79; 5'd14: g = 7'h50; 5'd15: g = 7'h71; 5'd16: g = 7'h38;
    5'd17: g = 7'h76; 5'd18: g = 7'h73; 5'd19: g = 7'h5c; default: g = 7'h00;
  endcase
  assign seg = ~g;                        // seg[0] = CA ... seg[6] = CG
  assign DP = ~dp[sel];
  assign AN = (g != 7'h00 || dp[sel]) ? ~(8'd1 << sel) : 8'hff;
endmodule
