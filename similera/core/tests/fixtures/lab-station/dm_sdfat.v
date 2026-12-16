// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// dm_sdfat: read a file from a FAT16 microSD card in SPI mode (own code, for SIMILERA's demos and tests). Used unchanged by both samples.
// Pins: SD_RESET (the card's power, on while low), SD_SCK (clock), SD_CMD (data to the card in SPI mode), SD_DAT[3] (CS, low-active),
// SD_DAT[0] (data from the card); SD_DAT[2:1] are released (not used in SPI mode).
// Clock: SCK = clk / SLOW_DIV (400 kHz at 100 MHz with the defaults) for the start-up, then clk / FAST_DIV (25 MHz). The top modules set
// both for their clock (on the board, clk = 25 MHz: SLOW_DIV 64, FAST_DIV 2, SCK 12.5 MHz). At SCK 25 MHz a byte takes about 36 clocks
// (32 for the eight bits, and the steps around them), so a 512-byte block takes about 0.19 ms (computed from the code, not measured).
//
// Start-up as sd-demo (report 65): SD_RESET low, CS high, 80 clocks at 400 kHz, CMD0, CMD8, CMD55 + ACMD41 until ready, CMD58; then 25 MHz.
// A command with no answer within 16 bytes starts the start-up again; at the fourth time `err` = 1, `done` pulses once and the module stops
// for good: `ready` stays low, and a card inserted later is not seen until the design is loaded again (CPU RESET does not restart it).
// `ready` rises when the card is ready. A `start` pulse then reads the file `name` (11 characters, the 8.3 name without the dot, padded with
// spaces, e.g. "SIMILERABMP") from the root folder:
//   block 0 (MBR): the first partition's start (bytes 454..457); its type (byte 450) must be 04h, 06h or 0Eh (FAT16) and the block must end
//     in 55h AAh. A card formatted without a partition table (the boot sector in block 0) is refused (err 2);
//   the partition's boot sector: sectors per cluster (13), reserved sectors (14..15), FATs (16), root entries (17..18), sectors per FAT (22..23);
//     the sector size is taken as 512 bytes (not read), and any FAT count other than 2 is taken as 1;
//   the root folder, one block at a time, until the name is found (first cluster at 26..27, size at 28..31) or the folder ends;
//     only short (8.3) names are compared; deleted entries (E5h), volume labels and folders (attribute bits 3 and 4; long-name entries
//     have bit 3 set) never match. Sub-folders are not searched;
//   the file's blocks with one CMD18 (multiple-block read) and CMD12 at the end.
// The file must be contiguous: SIMILERA's card builder writes files so; a fragmented file on a real card reads wrong (no FAT chain is followed).
// A file copied onto a freshly formatted card is normally contiguous (an expectation, not checked by this module).
// Each byte of the file comes out on `ob` with `ob_ok` high for one clock and its offset on `oidx`. `done` pulses at the end; `err` holds the
// reason of a failure (0 none, 1 the card does not answer, 2 not an MBR with a FAT16 partition, 3 the file was not found, 4 a read failed).
// Only block reads (CMD17 is not used: one CMD18 per read, ended by CMD12). SDHC cards (block addresses), as SIMILERA's card model by default.
// A standard-capacity card (byte addresses) reads wrong: the capacity bit in CMD58's answer is not checked. Files up to 32 MB (nblk, 16 bits).
module dm_sdfat #(parameter integer INIT_CLOCKS = 80, parameter integer SLOW_DIV = 250, parameter integer FAST_DIV = 4) (
  input  wire        clk,
  output wire        SD_RESET,
  output wire        SD_SCK,
  output wire        SD_CMD,
  inout  wire [3:0]  SD_DAT,
  input  wire        start,
  input  wire [87:0] name,
  output reg         ready = 1'b0,
  output reg         busy = 1'b0,
  output reg         done = 1'b0,
  output reg  [2:0]  err = 3'd0,
  output reg  [31:0] fsize = 32'd0,
  output reg  [15:0] nblk = 16'd0,        // blocks of the file
  output reg  [15:0] blk_done = 16'd0,    // blocks read so far
  output reg  [7:0]  ob = 8'h00,
  output reg         ob_ok = 1'b0,
  output reg  [31:0] oidx = 32'd0
);
  reg cs = 1'b1, sck = 1'b0, mosi = 1'b1;
  assign SD_RESET = 1'b0;                 // the card's power switch on the Nexys A7 is on when SD_RESET is low
  assign SD_SCK = sck;
  assign SD_CMD = mosi;
  // SD_DAT[0] (MISO) is only read and SD_DAT[2:1] are unused: they are left undriven here, not assigned 1'bz. Yosys resolves a read of
  // a bit that is always assigned z to that constant, and the board build then has no MISO at all (found in the netlist, 2026-12-11).
  assign SD_DAT[3] = cs;
  wire miso = SD_DAT[0];

  // ---------------------------------------------------------------- one byte, mode 0
  // `half` clocks for each half of an SCK period; MOSI changes while SCK is low, MISO is read as SCK rises (an undriven line reads as 1);
  // most significant bit first. xgo starts a byte (txin), xbusy is high until its eighth bit ends; rx then holds the byte received.
  reg [8:0] half = SLOW_DIV / 2, dcnt = 9'd0;
  reg [7:0] tx = 8'hFF, rx = 8'hFF, txin = 8'hFF;
  reg [3:0] nb = 4'd0;
  reg xgo = 1'b0, xbusy = 1'b0;
  always @(posedge clk) begin
    if (xgo) begin xbusy <= 1'b1; nb <= 4'd0; dcnt <= 9'd0; sck <= 1'b0; tx <= txin; mosi <= txin[7]; end
    else if (xbusy) begin
      if (dcnt == half - 9'd1) begin
        dcnt <= 9'd0;
        if (!sck) begin sck <= 1'b1; rx <= {rx[6:0], miso === 1'b0 ? 1'b0 : 1'b1}; end
        else begin
          sck <= 1'b0; nb <= nb + 4'd1;
          if (nb == 4'd7) begin xbusy <= 1'b0; mosi <= 1'b1; end
          else begin mosi <= tx[6]; tx <= {tx[6:0], 1'b1}; end
        end
      end else dcnt <= dcnt + 9'd1;
    end
  end

  // ---------------------------------------------------------------- steps
  // The state machine sends and receives one byte at a time through X1 -> X2 -> XW (start the byte, wait for it), then goes on at `ret`.
  // phase: which block is being read (P_MBR, P_BPB the boot sector, P_ROOT a block of the root folder, P_FILE the file).
  localparam [5:0] POWER = 0, FFS = 1, CMD = 2, CMDB = 3, R1W = 4, R1G = 5, EXTRA = 6, AFTER = 7, X1 = 8, X2 = 9, X3 = 10, TOKEN = 11,
                   DATA = 12, CRC = 13, DESEL = 14, IDLE = 15, NEXT = 16, STOP = 17, STOPR = 18, STOPB = 19, PLAN = 20, FAIL = 21, XW = 63;
  localparam [3:0] C0 = 0, C8 = 1, C55 = 2, C41 = 3, C58 = 4, C18 = 5, C12 = 6;
  localparam [2:0] P_MBR = 0, P_BPB = 1, P_ROOT = 2, P_FILE = 3;
  reg [5:0] st = POWER, ret = POWER;
  reg [3:0] cmd = C0;
  reg [2:0] phase = P_MBR;
  reg [15:0] cnt = 16'd0;
  reg [9:0] k = 10'd0;
  reg [2:0] ci = 3'd0, tries = 3'd0;
  reg [7:0] r1 = 8'hFF;
  reg [31:0] lba = 32'd0, part = 32'd0, root = 32'd0;
  reg [15:0] nread = 16'd0, rsv = 16'd0, rootn = 16'd0, fatsz = 16'd0, ri = 16'd0, clus = 16'd0;
  reg [7:0] spc = 8'd1, nfat = 8'd2;
  reg [31:0] fsz = 32'd0;
  reg found = 1'b0, match = 1'b1, endmark = 1'b0;
  wire [9:0] km1 = k - 10'd1;
  wire [4:0] ej = km1[4:0];               // offset in a 32-byte folder entry
  // the six bytes of a command: 40h + index, the 32-bit argument, the CRC byte (CMD0 and CMD8 carry their correct CRC, the others a dummy
  // 01h). ACMD41's argument 40000000h (bit 30, HCS) says that the host supports high-capacity cards.
  function [47:0] cmd_of(input [3:0] c, input [31:0] a);
    case (c)
      C0:  cmd_of = {8'h40, 32'h0, 8'h95};
      C8:  cmd_of = {8'h48, 32'h1AA, 8'h87};
      C55: cmd_of = {8'h77, 32'h0, 8'h01};
      C41: cmd_of = {8'h69, 32'h40000000, 8'h01};
      C58: cmd_of = {8'h7A, 32'h0, 8'h01};
      C18: cmd_of = {8'h52, a, 8'h01};
      default: cmd_of = {8'h4C, 32'h0, 8'h01};
    endcase
  endfunction
  wire [47:0] cmdw = cmd_of(cmd, lba);
  // spc * (cluster - 2) for a power-of-two spc up to 128
  function [31:0] clus_off(input [15:0] c, input [7:0] s);
    reg [31:0] v;
    begin
      v = {16'd0, c} - 32'd2;
      clus_off = s[7] ? v << 7 : s[6] ? v << 6 : s[5] ? v << 5 : s[4] ? v << 4 : s[3] ? v << 3 : s[2] ? v << 2 : s[1] ? v << 1 : v;
    end
  endfunction

  always @(posedge clk) begin
    xgo <= 1'b0; done <= 1'b0; ob_ok <= 1'b0;
    case (st)
      // 1000 clocks (10 us) with CS high, then INIT_CLOCKS clocks of FFh (the card's own start-up), then CMD0
      POWER: begin cs <= 1'b1; half <= SLOW_DIV / 2; cnt <= cnt + 16'd1; if (cnt == 16'd1000) begin cnt <= 16'd0; k <= 10'd0; st <= FFS; end end
      FFS: if (k == INIT_CLOCKS / 8) begin cmd <= C0; st <= CMD; end else begin k <= k + 10'd1; txin <= 8'hFF; ret <= FFS; st <= X1; end
      CMD: begin cs <= 1'b0; ci <= 3'd0; st <= CMDB; end
      CMDB: if (ci == 3'd6) begin cnt <= 16'd0; st <= R1W; end else begin txin <= cmdw[47 - 8 * ci -: 8]; ci <= ci + 3'd1; ret <= CMDB; st <= X1; end
      // R1: the first byte that is not FFh, within 16 bytes. CMD8 and CMD58 send four more bytes (read and not used).
      R1W: begin txin <= 8'hFF; ret <= R1G; st <= X1; end
      R1G: if (rx != 8'hFF) begin r1 <= rx; k <= 10'd0; st <= (cmd == C8 || cmd == C58) ? EXTRA : AFTER; end
           else if (cnt == 16'd16) begin
             cs <= 1'b1; cnt <= 16'd0;
             if (ready) begin err <= 3'd4; st <= FAIL; end
             else if (tries == 3'd3) begin err <= 3'd1; st <= FAIL; end
             else begin tries <= tries + 3'd1; st <= POWER; end
           end
           else begin cnt <= cnt + 16'd1; st <= R1W; end
      EXTRA: if (k == 10'd4) st <= AFTER; else begin k <= k + 10'd1; txin <= 8'hFF; ret <= EXTRA; st <= X1; end
      // what the answer means: CMD0 -> 01h (idle) goes on; ACMD41 repeats (with CMD55) until R1 is 00h (ready); after CMD58 the card is
      // ready and SCK goes to 25 MHz; a CMD18 answer other than 00h is a read error
      AFTER: case (cmd)
          C0: if (r1 == 8'h01) begin cmd <= C8; st <= DESEL; end else st <= POWER;
          C8: begin cmd <= C55; st <= DESEL; end
          C55: begin cmd <= C41; st <= CMD; end
          C41: begin cmd <= (r1 == 8'h00) ? C58 : C55; st <= DESEL; end
          C58: begin ready <= 1'b1; half <= FAST_DIV / 2; ret <= IDLE; st <= DESEL; cmd <= C18; end
          default: if (r1 == 8'h00) begin cnt <= 16'd0; st <= TOKEN; end else begin err <= 3'd4; st <= FAIL; end
        endcase
      // one FF with CS high between commands; then the next command, or `ret` once ready
      DESEL: begin cs <= 1'b1; txin <= 8'hFF; st <= X1; if (!ready) ret <= CMD; end
      IDLE: begin
        busy <= 1'b0;
        if (start) begin busy <= 1'b1; err <= 3'd0; phase <= P_MBR; lba <= 32'd0; nread <= 16'd1; blk_done <= 16'd0; st <= NEXT; end
      end
      // a read of nread blocks from lba
      NEXT: begin cmd <= C18; cs <= 1'b0; ci <= 3'd0; k <= 10'd0; found <= 1'b0; endmark <= 1'b0; st <= CMDB; end
      // each block starts with the data token FEh (waited for up to 4000 bytes), then 512 data bytes and two CRC bytes (not checked)
      TOKEN: begin txin <= 8'hFF; ret <= X3; st <= X1; end
      X3: if (rx == 8'hFE) begin k <= 10'd0; match <= 1'b1; st <= DATA; end
          else if (cnt == 16'd4000) begin err <= 3'd4; st <= FAIL; end
          else begin cnt <= cnt + 16'd1; st <= TOKEN; end
      // rx holds byte k-1 of the block (k = 0: the token)
      DATA: begin
        if (k != 10'd0) case (phase)
          P_MBR: begin
            if (km1 >= 10'd454 && km1 <= 10'd457) part <= {rx, part[31:8]};
            if (km1 == 10'd450 && rx != 8'h0E && rx != 8'h06 && rx != 8'h04) found <= 1'b1;   // not FAT16: a flag, checked at the end
            if (km1 == 10'd510 && rx != 8'h55) found <= 1'b1;
            if (km1 == 10'd511 && rx != 8'hAA) found <= 1'b1;
          end
          P_BPB: begin
            if (km1 == 10'd13) spc <= rx;
            if (km1 == 10'd14) rsv[7:0] <= rx;  if (km1 == 10'd15) rsv[15:8] <= rx;
            if (km1 == 10'd16) nfat <= rx;
            if (km1 == 10'd17) rootn[7:0] <= rx; if (km1 == 10'd18) rootn[15:8] <= rx;
            if (km1 == 10'd22) fatsz[7:0] <= rx; if (km1 == 10'd23) fatsz[15:8] <= rx;
          end
          // a folder entry: name (0..10), attributes (11), first cluster (26..27), size (28..31); a first byte 00h ends the folder
          P_ROOT: if (!found && !endmark) begin
            if (ej == 5'd0) begin match <= (rx == name[87:80]) && rx != 8'hE5; if (rx == 8'h00) endmark <= 1'b1; end
            else if (ej <= 5'd10) begin if (rx != name[87 - 8 * ej -: 8]) match <= 1'b0; end
            else if (ej == 5'd11) begin if (rx[3] || rx[4]) match <= 1'b0; end           // a volume label or a folder
            else if (ej == 5'd26) clus[7:0] <= rx; else if (ej == 5'd27) clus[15:8] <= rx;
            else if (ej >= 5'd28) begin fsz <= {rx, fsz[31:8]}; if (ej == 5'd31 && match) found <= 1'b1; end
          end
          default: begin                  // P_FILE: every byte out, `ob_ok` only for bytes inside the file (not the last block's padding)
            ob <= rx; ob_ok <= ({blk_done, 9'd0} + km1) < fsize; oidx <= {blk_done, 9'd0} + km1;
          end
        endcase
        if (k == 10'd512) begin k <= 10'd0; st <= CRC; end
        else begin k <= k + 10'd1; txin <= 8'hFF; ret <= DATA; st <= X1; end
      end
      CRC: if (k == 10'd2) begin
             blk_done <= blk_done + 16'd1;
             if (blk_done + 16'd1 == nread) st <= STOP;
             else begin cnt <= 16'd0; st <= TOKEN; end
           end else begin k <= k + 10'd1; txin <= 8'hFF; ret <= CRC; st <= X1; end
      // CMD12: six bytes, then R1 after the stuff byte, then busy until FF
      STOP: begin cmd <= C12; ci <= 3'd0; st <= STOPR; ret <= STOPR; end
      STOPR: if (ci != 3'd6) begin txin <= cmd_of(C12, 32'd0) >> (8 * (5 - ci)); ci <= ci + 3'd1; ret <= STOPR; st <= X1; end
             else begin cnt <= 16'd0; ci <= 3'd7; st <= STOPB; end
      STOPB: begin
        // ci 7: waiting for R1 (not FF), then busy (00) until FF
        if (ci == 3'd7 && rx != 8'hFF && cnt != 16'd0) ci <= 3'd0;
        else if (ci == 3'd0 && rx == 8'hFF) begin cs <= 1'b1; st <= PLAN; end
        if (cnt == 16'd2000) begin err <= 3'd4; st <= FAIL; end
        else if (!(ci == 3'd0 && rx == 8'hFF)) begin cnt <= cnt + 16'd1; txin <= 8'hFF; ret <= STOPB; st <= X1; end
      end
      // what the block just read means, and the next read
      PLAN: case (phase)
          P_MBR: if (found || part == 32'd0) begin err <= 3'd2; st <= FAIL; end
                 else begin phase <= P_BPB; lba <= part; nread <= 16'd1; blk_done <= 16'd0; st <= NEXT; end
          P_BPB: begin
            // the root folder follows the reserved sectors and the FATs; the data area (cluster 2) follows the root folder's
            // rootn / 16 blocks (32-byte entries, 16 a block)
            root <= part + {16'd0, rsv} + ((nfat == 8'd2) ? {15'd0, fatsz, 1'b0} : {16'd0, fatsz});
            ri <= 16'd0; phase <= P_ROOT; st <= PLAN; nread <= 16'd1; blk_done <= 16'd0; found <= 1'b0; lba <= 32'd0;
          end
          default: begin
            // P_ROOT (first entry here with lba 0: read root + 0)
            if (phase == P_ROOT && found) begin
              lba <= root + {20'd0, rootn[15:4]} + clus_off(clus, spc);
              fsize <= fsz; nblk <= fsz[24:9] + (fsz[8:0] != 9'd0 ? 16'd1 : 16'd0);
              nread <= fsz[24:9] + (fsz[8:0] != 9'd0 ? 16'd1 : 16'd0); blk_done <= 16'd0; oidx <= 32'd0;
              phase <= P_FILE; st <= (fsz == 32'd0) ? FAIL : NEXT; if (fsz == 32'd0) err <= 3'd3;
            end else if (phase == P_ROOT && lba != 32'd0 && (endmark || ri + 16'd1 >= {4'd0, rootn[15:4]})) begin err <= 3'd3; st <= FAIL; end
            else if (phase == P_ROOT) begin
              if (lba != 32'd0) ri <= ri + 16'd1;
              lba <= root + {16'd0, (lba != 32'd0) ? ri + 16'd1 : 16'd0}; nread <= 16'd1; blk_done <= 16'd0; st <= NEXT;
            end else begin done <= 1'b1; st <= IDLE; end
          end
        endcase
      // a failure: `done` pulses with `err` set; once the card was ready, a new `start` may try again
      FAIL: begin cs <= 1'b1; busy <= 1'b0; done <= 1'b1; st <= ready ? IDLE : 6'd62; end
      6'd62: ;                            // the card never answered: stay here
      X1: begin xgo <= 1'b1; st <= X2; end
      X2: st <= XW;
      XW: if (!xbusy) st <= ret;
      default: st <= POWER;
    endcase
  end
endmodule
