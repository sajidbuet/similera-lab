// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// sd-demo (report 65 section 3.8): a microSD card in SPI mode, mode 0. SD_RESET low, start-up clocks with CS high at 400 kHz, then CMD0, CMD8,
// CMD55 + ACMD41 until ready, CMD58; then 25 MHz, read block 0 (byte 510 on LED[7:0]), write block 100 with i XOR 5A, read it back (LED[15]
// when every byte matches). LED[14]: the card is ready (CMD58 done). LED[13]: a command got an error reply. A command with no reply (16 bytes
// of FF) starts again from the start-up clocks.
// Parameters: BYTE_ADDR 1 sends byte addresses (SDSC), 0 block numbers; RESET_LOW 0 leaves SD_RESET high; INIT_CLOCKS start-up clocks;
// SLOW_DIV and FAST_DIV divide the 100 MHz clock (250: 400 kHz, 4: 25 MHz).
module sd_demo #(parameter BYTE_ADDR = 0, parameter RESET_LOW = 1, parameter INIT_CLOCKS = 80, parameter SLOW_DIV = 250, parameter FAST_DIV = 4) (
  input  wire CLK100MHZ,
  output wire SD_RESET,
  input  wire SD_CD,
  output wire SD_SCK,
  output wire SD_CMD,
  inout  wire [3:0] SD_DAT,
  output wire [15:0] LED
);
  wire clk = CLK100MHZ;
  reg cs = 1'b1, sck = 1'b0, mosi = 1'b1;
  assign SD_RESET = RESET_LOW ? 1'b0 : 1'b1;
  assign SD_SCK = sck;
  assign SD_CMD = mosi;
  // DAT3 is the chip select; DAT0 (MISO) is only read and DAT1, DAT2 are unused: those three are left undriven. (Assigning them 1'bz and
  // reading DAT0 made Yosys turn the read into a constant: no card input on the board. Found 2026-12-11.)
  assign SD_DAT[3] = cs;
  wire miso = SD_DAT[0];

  // ---------------------------------------------------------------- one byte, mode 0 (MOSI changes on the falling edge, MISO read on the rising edge)
  reg [8:0] half = SLOW_DIV / 2, dcnt = 9'd0;
  reg [7:0] tx = 8'hFF, rx = 8'hFF, txin = 8'hFF;
  reg [3:0] nb = 4'd0;
  reg xgo = 1'b0, xbusy = 1'b0;
  always @(posedge clk) begin
    if (xgo) begin xbusy <= 1'b1; nb <= 4'd0; dcnt <= 9'd0; sck <= 1'b0; tx <= txin; mosi <= txin[7]; end
    else if (xbusy) begin
      if (dcnt == half - 9'd1) begin
        dcnt <= 9'd0;
        if (!sck) begin sck <= 1'b1; rx <= {rx[6:0], miso}; end
        else begin
          sck <= 1'b0; nb <= nb + 4'd1;
          if (nb == 4'd7) begin xbusy <= 1'b0; mosi <= 1'b1; end
          else begin mosi <= tx[6]; tx <= {tx[6:0], 1'b1}; end
        end
      end else dcnt <= dcnt + 9'd1;
    end
  end

  // ---------------------------------------------------------------- the steps
  localparam [5:0] POWER = 0, FFS = 1, CMD = 2, CMDB = 3, R1W = 4, R1G = 5, EXTRA = 6, AFTER = 7, X1 = 8, X2 = 9, X3 = 10,
                   TOKEN = 11, DATA = 12, CRC = 13, WTOK = 14, WDATA = 15, WCRC = 16, WRESP = 17, BUSY = 18, DONE = 19, DESEL = 20;
  reg [5:0] st = POWER, ret = POWER;
  reg [4:0] step = 5'd0;          // which command
  reg [15:0] cnt = 16'd0;
  reg [9:0] k = 10'd0;
  reg [2:0] ci = 3'd0;
  wire [9:0] km1 = k - 10'd1;
  reg [7:0] r1 = 8'hFF;
  reg [31:0] ext = 32'd0;
  reg ready = 1'b0, ok = 1'b0, err = 1'b0, match = 1'b1;
  reg [7:0] b510 = 8'h00;
  localparam [4:0] S_CMD0 = 0, S_CMD8 = 1, S_CMD55 = 2, S_ACMD41 = 3, S_CMD58 = 4, S_RD0 = 5, S_WR = 6, S_RD100 = 7, S_END = 8;
  function [31:0] addr(input [31:0] blk); addr = BYTE_ADDR ? blk * 512 : blk; endfunction
  // the six bytes of the command of `step` (index, argument, CRC7 and end bit; the CRC only matters for CMD0 and CMD8)
  function [47:0] cmd_of(input [4:0] s);
    case (s)
      S_CMD0:   cmd_of = {8'h40, 32'h0, 8'h95};
      S_CMD8:   cmd_of = {8'h48, 32'h1AA, 8'h87};
      S_CMD55:  cmd_of = {8'h77, 32'h0, 8'h01};
      S_ACMD41: cmd_of = {8'h69, 32'h40000000, 8'h01};
      S_CMD58:  cmd_of = {8'h7A, 32'h0, 8'h01};
      S_RD0:    cmd_of = {8'h51, addr(0), 8'h01};
      S_WR:     cmd_of = {8'h58, addr(100), 8'h01};
      default:  cmd_of = {8'h51, addr(100), 8'h01};
    endcase
  endfunction
  wire [47:0] cmdw = cmd_of(step);

  always @(posedge clk) begin
    xgo <= 1'b0;
    case (st)
      // power up: SD_RESET as set, CS high, 10 us; then the start-up clocks
      POWER: begin cs <= 1'b1; half <= SLOW_DIV / 2; ready <= 1'b0; cnt <= cnt + 16'd1; if (cnt == 16'd1000) begin cnt <= 16'd0; k <= 10'd0; st <= FFS; end end
      FFS: if (k == INIT_CLOCKS / 8) begin step <= S_CMD0; st <= CMD; end else begin k <= k + 10'd1; txin <= 8'hFF; ret <= FFS; st <= X1; end
      // a command: CS low, six bytes, then up to 16 bytes for R1
      CMD: begin cs <= 1'b0; ci <= 3'd0; st <= CMDB; end
      CMDB: if (ci == 3'd6) begin cnt <= 16'd0; st <= R1W; end else begin txin <= cmdw[47 - 8 * ci -: 8]; ci <= ci + 3'd1; ret <= CMDB; st <= X1; end
      R1W: begin txin <= 8'hFF; ret <= R1G; st <= X1; end
      R1G: if (rx != 8'hFF) begin r1 <= rx; k <= 10'd0; ext <= 32'd0; st <= (step == S_CMD8 || step == S_CMD58) ? EXTRA : AFTER; end
           else if (cnt == 16'd16) begin cs <= 1'b1; cnt <= 16'd0; st <= POWER; end   // no reply: start again
           else begin cnt <= cnt + 16'd1; st <= R1W; end
      EXTRA: if (k == 10'd4) st <= AFTER; else begin
               if (k != 10'd0) ext <= {ext[23:0], rx};
               k <= k + 10'd1; txin <= 8'hFF; ret <= EXTRA; st <= X1;
             end
      AFTER: begin
        if (step == S_CMD8 || step == S_CMD58) ext <= {ext[23:0], rx};
        case (step)
          S_CMD0: if (r1 == 8'h01) begin step <= S_CMD8; st <= DESEL; end else begin st <= POWER; cnt <= 0; end
          S_CMD8: begin step <= S_CMD55; st <= DESEL; end
          S_CMD55: begin step <= S_ACMD41; st <= CMD; end
          S_ACMD41: begin step <= (r1 == 8'h00) ? S_CMD58 : S_CMD55; st <= DESEL; end
          S_CMD58: begin ready <= 1'b1; half <= FAST_DIV / 2; step <= S_RD0; st <= DESEL; end
          S_RD0, S_RD100: if (r1 == 8'h00) begin cnt <= 16'd0; st <= TOKEN; end else begin err <= 1'b1; step <= S_END; st <= DESEL; end
          default: if (r1 == 8'h00) begin txin <= 8'hFF; ret <= WTOK; st <= X1; end else begin err <= 1'b1; step <= S_END; st <= DESEL; end
        endcase
      end
      // one FF with CS high between commands
      DESEL: begin cs <= 1'b1; txin <= 8'hFF; ret <= (step == S_END) ? DONE : CMD; st <= X1; end
      // a read: wait for FE, then 512 bytes and the CRC
      TOKEN: begin txin <= 8'hFF; ret <= X3; st <= X1; end
      X3: if (rx == 8'hFE) begin k <= 10'd0; match <= 1'b1; st <= DATA; end
          else if (cnt == 16'd1000) begin err <= 1'b1; step <= S_END; st <= DESEL; end
          else begin cnt <= cnt + 16'd1; st <= TOKEN; end
      // rx holds byte k-1 (k = 0: the token)
      DATA: begin
              if (k != 10'd0) begin
                if (step == S_RD0 && km1 == 10'd510) b510 <= rx;
                if (step == S_RD100 && rx != (km1[7:0] ^ 8'h5A)) match <= 1'b0;
              end
              if (k == 10'd512) begin k <= 10'd0; st <= CRC; end
              else begin k <= k + 10'd1; txin <= 8'hFF; ret <= DATA; st <= X1; end
            end
      CRC: if (k == 10'd2) begin
             if (step == S_RD100) ok <= match;
             step <= (step == S_RD0) ? S_WR : S_END; st <= DESEL;
           end else begin k <= k + 10'd1; txin <= 8'hFF; ret <= CRC; st <= X1; end
      // a write: FE, 512 bytes of i XOR 5A, two CRC bytes (not checked by the card), the data response, busy
      WTOK: begin k <= 10'd0; txin <= 8'hFE; ret <= WDATA; st <= X1; end
      WDATA: if (k == 10'd512) begin k <= 10'd0; st <= WCRC; end else begin txin <= k[7:0] ^ 8'h5A; k <= k + 10'd1; ret <= WDATA; st <= X1; end
      WCRC: if (k == 10'd2) begin cnt <= 16'd0; st <= WRESP; end else begin k <= k + 10'd1; txin <= 8'hFF; ret <= WCRC; st <= X1; end
      WRESP: begin txin <= 8'hFF; ret <= BUSY; st <= X1; end
      BUSY: if (cnt == 16'd0 && (rx & 8'h1F) != 8'h05) begin err <= 1'b1; step <= S_END; st <= DESEL; end
            else if (cnt != 16'd0 && rx == 8'hFF) begin step <= S_RD100; st <= DESEL; end
            else begin cnt <= cnt + 16'd1; txin <= 8'hFF; ret <= BUSY; st <= X1; end
      X1: begin xgo <= 1'b1; st <= X2; end
      X2: st <= 6'd63;
      6'd63: if (!xbusy) st <= ret;
      DONE: cs <= 1'b1;
      default: st <= POWER;
    endcase
  end
  assign LED = {ok, ready, err, 5'd0, b510};
endmodule
