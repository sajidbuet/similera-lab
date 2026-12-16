// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// A microSD card in SPI mode (report 65), after the SD Association's Physical Layer Simplified Specification v9.10, section 7 (SPI mode),
// sections 4.3.13, 4.3.14, 4.5 and 5.1 to 5.3 (OCR, CID, CSD 1.0 and 2.0); section and table numbers in report 65 section 3.4. No delays: it
// runs on the edges of SCK, so the same text runs in Icarus, Verilator's timing testbench and the fast path. Commands are sampled on the
// rising edge, the card's byte changes on the falling edge (SPI modes 0 and 3). Bytes are counted from the fall of CS (7.2).
// What the card holds comes at run time: `+similera_sd_src=<image>` (none: blank), `+similera_sd_blocks=<n>` (512-byte blocks),
// `+similera_sd_hc=<0|1>` (SDHC, else SDSC). The source is opened read-only. Written blocks go to the journal JNL (4-byte block number, most
// significant first, then the 512 bytes; flushed after each block) and are read back from it. Every event goes to the log LOG, one line each,
// tab-separated, the time in ps. Every $fseek result is used (Verilator 5.053 drops a $fseek whose result is not read: report 65 section 2.3).
// Not modelled: the native SD bus, CRC checking after CMD59, erase, write protection, lock, the card's own timing (fixed byte counts, report 65
// section 3.3).
module similera_sd_spi #(parameter integer INS0 = 1, parameter JNL = "board_sd.jnl", parameter LOG = "board_sd.log") (input wire sck, input wire cmd, input wire cs, input wire rst, output wire drv, output wire q, output wire cd);
  integer ins = INS0;
  localparam integer OBN = 600, JMAX = 65536, LOGMAX = 20000;
  localparam [1:0] RX_CMD = 2'd0, RX_TOKEN = 2'd1, RX_DATA = 2'd2;
  // the card's files and size
  reg [8*1024-1:0] src;
  integer sf = 0, jf = 0, lf = 0, hc = 1, nblk = 131072, capb = 0, jn = 0, ioerr = 0;
  reg [31:0] jtab [0:JMAX-1];
  reg [7:0] csd [0:15];
  reg [7:0] cid [0:15];
  // the card's state
  reg spi = 1'b0, idle = 1'b1, ready = 1'b0, cmd8 = 1'b0, app = 1'b0, crc_on = 1'b0, first = 1'b1;
  reg w74 = 1'b0, w400 = 1'b0, whcs = 1'b0;
  integer n41 = 0, blen = 512, pre = 0, ins_seen = -1, nfall = 0, nfall_seen = 0;
  // bytes in and out
  reg [7:0] rb = 8'hFF, nxt = 8'hFF, osr = 8'hFF;
  integer bitn = 0, cn = 0, wn = 0, olen = 0, opos = 0, bend = 0;
  reg [1:0] rx = RX_CMD;
  reg [7:0] cb [0:5];
  reg [7:0] ob [0:OBN-1];
  reg [7:0] wb [0:511];
  reg [7:0] blk [0:511];
  reg wmulti = 1'b0, rdm = 1'b0;
  reg [31:0] wblk = 0, raddr = 0;
  // the log
  integer nl = 0, ncard = 0, p13 = 0;
  reg [63:0] p13t = 0;
  reg [31:0] p13a = 0;
  reg [7:0] p13r1 = 0, p13r2 = 0;
  real tlast = -1.0;
  integer i, k, c, found, sum;
  reg [15:0] crc;
  reg [6:0] c7;
  reg [5:0] idx;
  reg [31:0] arg;
  reg [7:0] r1;

  assign drv = (ins != 0) && spi && (cs === 1'b0);
  assign q = osr[7];
  assign cd = (ins != 0);

  function [6:0] crc7_b(input [6:0] cc, input [7:0] d);
    integer j; reg [6:0] x;
    begin x = cc; for (j = 7; j >= 0; j = j - 1) x = (x[6] ^ d[j]) ? ({x[5:0], 1'b0} ^ 7'h09) : {x[5:0], 1'b0}; crc7_b = x; end
  endfunction
  function [15:0] crc16_b(input [15:0] cc, input [7:0] d);
    integer j; reg [15:0] x;
    begin x = cc; for (j = 7; j >= 0; j = j - 1) x = (x[15] ^ d[j]) ? ({x[14:0], 1'b0} ^ 16'h1021) : {x[14:0], 1'b0}; crc16_b = x; end
  endfunction
  function [63:0] tps(input integer dummy);
    tps = $realtime * 1000.0;
  endfunction

  // ---------------------------------------------------------------- the log (every line flushed)
  task flush13;
    begin
      if (p13 > 1) begin $fwrite(lf, "%0d\tcmd\t13\t%08h\t%02h %02h\tx%0d\n", p13t, p13a, p13r1, p13r2, p13); $fflush(lf); nl = nl + 1; end
      p13 = 0;
    end
  endtask
  task room;
    begin
      if (nl + ncard == LOGMAX) begin $fwrite(lf, "%0d\tlog full\n", tps(0)); $fflush(lf); nl = nl + 1; end
    end
  endtask
  // the text of `warn` is in `ms`, set by the caller (a wide task input costs on every call of the inlined block in Verilator; report 69 section 8)
  reg [8*160-1:0] ms;
  task warn;
    begin
      $display("SIMILERA sd: %0s (at %0d ps)", ms, tps(0));
      if (lf != 0 && nl + ncard < LOGMAX) begin if (p13 > 0) flush13; $fwrite(lf, "%0d\twarn\t%0s\n", tps(0), ms); $fflush(lf); nl = nl + 1; room; end
    end
  endtask
  // a command and its reply: n = 0 none, 1 R1, 2 R2, 5 R3 or R7 (the 4 bytes in `ext`)
  task logcmd(input [5:0] ix, input [31:0] a, input integer n, input [7:0] r, input [7:0] r2, input [31:0] ext);
    begin
      if (lf != 0 && nl + ncard < LOGMAX) begin
        if (ix == 6'd13 && n == 2 && p13 > 0 && a == p13a && r == p13r1 && r2 == p13r2) begin p13 = p13 + 1; p13t = tps(0); end
        else begin
          if (p13 > 0) flush13;
          case (n)
            0: $fwrite(lf, "%0d\tcmd\t%0d\t%08h\t-\n", tps(0), ix, a);
            1: $fwrite(lf, "%0d\tcmd\t%0d\t%08h\t%02h\n", tps(0), ix, a, r);
            2: $fwrite(lf, "%0d\tcmd\t%0d\t%08h\t%02h %02h\n", tps(0), ix, a, r, r2);
            default: $fwrite(lf, "%0d\tcmd\t%0d\t%08h\t%02h %08h\n", tps(0), ix, a, r, ext);
          endcase
          $fflush(lf); nl = nl + 1; room;
          if (ix == 6'd13 && n == 2) begin p13 = 1; p13a = a; p13r1 = r; p13r2 = r2; end
        end
      end
    end
  endtask
  task logblk(input integer wr, input [31:0] b, input integer s, input [7:0] resp, input integer off, input integer len);
    begin
      if (lf != 0 && nl + ncard < LOGMAX) begin
        if (p13 > 0) flush13;
        if (wr != 0) $fwrite(lf, "%0d\twrite\t%0d\t%08h\t%02h\n", tps(0), b, s, resp);
        else if (len == 512) $fwrite(lf, "%0d\tread\t%0d\t%08h\n", tps(0), b, s);
        else $fwrite(lf, "%0d\tread\t%0d\t%08h\t%0d+%0d\n", tps(0), b, s, off, len);
        $fflush(lf); nl = nl + 1; room;
      end
    end
  endtask

  // ---------------------------------------------------------------- registers (section 5)
  task make_regs;
    integer m, best, bm, bc, cs1;
    begin
      for (i = 0; i < 16; i = i + 1) begin csd[i] = 8'h00; cid[i] = 8'h00; end
      if (hc != 0) begin
        // CSD 2.0 (Table 5-16): C_SIZE = size / 512 KiB - 1
        k = nblk / 1024 - 1; if (k < 0) k = 0;
        capb = (k + 1) * 1024;
        csd[0] = 8'h40; csd[1] = 8'h0E; csd[2] = 8'h00; csd[3] = 8'h32; csd[4] = 8'h5B; csd[5] = 8'h59;
        csd[7] = (k >> 16) & 8'h3F; csd[8] = (k >> 8) & 8'hFF; csd[9] = k & 8'hFF;
        csd[10] = 8'h7F; csd[11] = 8'h80; csd[12] = 8'h0A; csd[13] = 8'h40;
      end else begin
        // CSD 1.0 (Table 5-4), READ_BL_LEN 9: the largest (C_SIZE + 1) * 2^(C_SIZE_MULT + 2) blocks that fits the image
        best = 0; bm = 0; bc = 0;
        for (m = 0; m < 8; m = m + 1) begin
          cs1 = nblk / (4 << m); if (cs1 > 4096) cs1 = 4096;
          if (cs1 >= 1 && cs1 * (4 << m) > best) begin best = cs1 * (4 << m); bm = m; bc = cs1 - 1; end
        end
        capb = best;
        csd[0] = 8'h00; csd[1] = 8'h0E; csd[2] = 8'h00; csd[3] = 8'h32; csd[4] = 8'h5B; csd[5] = 8'h59;
        csd[6] = 8'h80 | ((bc >> 10) & 8'h03);                      // READ_BL_PARTIAL 1, C_SIZE[11:10]
        csd[7] = (bc >> 2) & 8'hFF;                                  // C_SIZE[9:2]
        csd[8] = ((bc & 3) << 6);                                    // C_SIZE[1:0], currents 0
        csd[9] = (bm >> 1) & 8'h03;                                  // C_SIZE_MULT[2:1]
        csd[10] = ((bm & 1) << 7) | 8'h7F;                           // C_SIZE_MULT[0], ERASE_BLK_EN 1, SECTOR_SIZE[6:1]
        csd[11] = 8'h80; csd[12] = 8'h0A; csd[13] = 8'h40;           // SECTOR_SIZE[0]; R2W_FACTOR 2, WRITE_BL_LEN 9
      end
      // CID (Table 5-2): MID 00, OID 0000, PNM "SIMLR", PRV 1.0, PSN 1, MDT 2026-01
      cid[3] = "S"; cid[4] = "I"; cid[5] = "M"; cid[6] = "L"; cid[7] = "R"; cid[8] = 8'h10; cid[12] = 8'h01; cid[13] = 8'h01; cid[14] = 8'hA1;
      c7 = 0; for (i = 0; i < 15; i = i + 1) c7 = crc7_b(c7, csd[i]); csd[15] = {c7, 1'b1};
      c7 = 0; for (i = 0; i < 15; i = i + 1) c7 = crc7_b(c7, cid[i]); cid[15] = {c7, 1'b1};
    end
  endtask

  initial begin
    src = 0;
    if (!$value$plusargs("similera_sd_src=%s", src)) src = 0;
    if (!$value$plusargs("similera_sd_blocks=%d", nblk)) nblk = 131072;
    if (!$value$plusargs("similera_sd_hc=%d", hc)) hc = 1;
    if (src != 0) begin sf = $fopen(src, "rb"); if (sf == 0) $display("SIMILERA sd: cannot open the card image %0s; the card reads as blank", src); end
    jf = $fopen(JNL, "w+b");
    lf = $fopen(LOG, "w");
    if (jf == 0) $display("SIMILERA sd: cannot write the journal %0s; writes get a write error", JNL);
    make_regs;
    ins_seen = (ins != 0) ? 1 : 0;
  end
  // the last folded CMD13 line (a final block may not call a task in Icarus)
  final if (lf != 0 && p13 > 1) begin $fwrite(lf, "%0d\tcmd\t13\t%08h\t%02h %02h\tx%0d\n", p13t, p13a, p13r1, p13r2, p13); $fflush(lf); end

  // ---------------------------------------------------------------- blocks
  // block `b` into blk: from the journal (its latest entry) if written, else from the source, else 00
  task fetch(input [31:0] b);
    begin
      found = -1;
      for (i = jn - 1; i >= 0 && found < 0; i = i - 1) if (jtab[i] == b) found = i;
      if (found >= 0) begin
        if ($fseek(jf, found * 516 + 4, 0) != 0) ioerr = 1;
        for (i = 0; i < 512; i = i + 1) begin c = $fgetc(jf); blk[i] = (c < 0) ? 8'h00 : c[7:0]; end
      end else if (sf != 0) begin
        if ($fseek(sf, b * 512, 0) != 0) ioerr = 1;
        for (i = 0; i < 512; i = i + 1) begin c = $fgetc(sf); blk[i] = (c < 0) ? 8'h00 : c[7:0]; end
      end else for (i = 0; i < 512; i = i + 1) blk[i] = 8'h00;
      if (ioerr != 0) begin ioerr = 0; begin ms = "a seek in the card image or the journal failed; the block may be wrong"; warn; end end
    end
  endtask
  task put(input [7:0] v); begin if (olen < OBN) begin ob[olen] = v; olen = olen + 1; end end endtask
  task reply(input [7:0] v); begin olen = 0; opos = 0; bend = 0; put(8'hFF); put(v); end endtask
  // a data block of the read at byte address `a` (SDSC) or block `a` (SDHC): two FF, FE, the data, CRC16
  task send_block(input [31:0] a);
    integer off, len;
    reg [31:0] b;
    begin
      if (hc != 0) begin b = a; off = 0; len = 512; end else begin b = a >> 9; off = a & 511; len = blen; end
      fetch(b);
      crc = 16'h0000; sum = 0;
      put(8'hFF); put(8'hFF); put(8'hFE);
      for (i = off; i < off + len; i = i + 1) begin put(blk[i]); crc = crc16_b(crc, blk[i]); sum = sum + blk[i]; end
      put(crc[15:8]); put(crc[7:0]);
      logblk(0, b, sum, 8'h00, off, len);
    end
  endtask
  // whether a block access at `a` is inside the card (0), beyond it (40, parameter error) or crosses a 512-byte block on SDSC (20, address error)
  function [7:0] addr_err(input [31:0] a, input integer len);
    begin
      if (hc != 0) addr_err = (a >= capb) ? 8'h40 : 8'h00;
      else if ({32'd0, a} + len > {32'd0, capb} * 512) addr_err = 8'h40;
      else if ((a & 511) + len > 512) addr_err = 8'h20;
      else addr_err = 8'h00;
    end
  endfunction

  // ---------------------------------------------------------------- a command (section 3.4 of report 65)
  task do_cmd;
    reg crcok, a;
    reg [7:0] e;
    begin
      idx = cb[0][5:0]; arg = {cb[1], cb[2], cb[3], cb[4]};
      c7 = 0; for (i = 0; i < 5; i = i + 1) c7 = crc7_b(c7, cb[i]);
      crcok = (c7 == cb[5][7:1]);
      a = app; app = 1'b0;
      rdm = 1'b0;
      if (!spi) begin
        // SD mode: only CMD0 with CS low and a good CRC selects SPI mode (7.2.1, 7.2.2)
        olen = 0; opos = 0; bend = 0;
        if (idx == 6'd0 && cs !== 1'b0) begin logcmd(idx, arg, 0, 0, 0, 0); begin ms = "CMD0 with CS high asks for the native SD bus, which is not modelled; the card does not answer"; warn; end end
        else if (idx == 6'd0 && !crcok) begin logcmd(idx, arg, 0, 0, 0, 0); begin ms = "CMD0 has a bad CRC7 (the card is still in SD mode and ignores it; a valid CMD0 ends in 95)"; warn; end end
        else if (idx == 6'd0) begin
          if (first) begin
            if (rst !== 1'b0) begin ms = "SD_RESET is not driven low: on the board the card has no power"; warn; end
            if (pre < 74) begin ms = "fewer than 74 clocks with CS high before the first CMD0"; warn; end
            first = 1'b0;
          end
          spi = 1'b1; idle = 1'b1; ready = 1'b0; cmd8 = 1'b0; n41 = 0; blen = 512; crc_on = 1'b0;
          reply(8'h01); logcmd(idx, arg, 1, 8'h01, 0, 0);
        end else logcmd(idx, arg, 0, 0, 0, 0);
      end else begin
        r1 = {7'd0, idle};
        if (idx == 6'd0) begin
          idle = 1'b1; ready = 1'b0; cmd8 = 1'b0; n41 = 0; blen = 512; crc_on = 1'b0;
          reply(8'h01); logcmd(idx, arg, 1, 8'h01, 0, 0);
        end else if (idx == 6'd8 && !crcok) begin
          // Table 7-5: a bad CRC on CMD8 gets R1 with the CRC error bit only
          reply(r1 | 8'h08); logcmd(idx, arg, 1, r1 | 8'h08, 0, 0);
          begin ms = "CMD8 has a bad CRC7 (the card answers 09; CMD8 0x1AA ends in 87)"; warn; end
        end else if (idx == 6'd8 && idle) begin
          // R7 (7.3.2.6, Table 7-5): voltage accepted only for VHS 0001b
          e = (arg[11:8] == 4'b0001) ? 8'h01 : 8'h00;
          if (e != 0) cmd8 = 1'b1;
          reply(r1); put(8'h00); put(8'h00); put(e); put(arg[7:0]);
          logcmd(idx, arg, 5, r1, 0, {16'h0000, e, arg[7:0]});
        end else if (idx == 6'd55) begin
          app = 1'b1; reply(r1); logcmd(idx, arg, 1, r1, 0, 0);
        end else if (a && idx == 6'd41) begin
          if (hc != 0 && (!cmd8 || !arg[30])) begin
            if (!whcs) begin whcs = 1'b1; begin ms = cmd8 ? "ACMD41 with HCS = 0 on an SDHC card: the card stays busy (idle)" : "ACMD41 without CMD8 first on an SDHC card: the card stays busy (idle)"; warn; end end
          end else begin
            n41 = n41 + 1;
            if (n41 >= 3) begin idle = 1'b0; ready = 1'b1; end
          end
          reply({7'd0, idle}); logcmd(idx, arg, 1, {7'd0, idle}, 0, 0);
        end else if (idx == 6'd58) begin
          reply(r1); put({ready, ready & (hc != 0), 6'd0}); put(8'hFF); put(8'h80); put(8'h00);
          logcmd(idx, arg, 5, r1, 0, {ready, ready & (hc != 0), 6'd0, 24'hFF8000});
        end else if (idx == 6'd59) begin
          crc_on = arg[0]; reply(r1); logcmd(idx, arg, 1, r1, 0, 0);
        end else if (idle) begin
          // 7.2.7: in the idle state only CMD0, CMD8, ACMD41, CMD58 and CMD59 are valid
          reply(8'h05); logcmd(idx, arg, 1, 8'h05, 0, 0);
        end else if (a && (idx == 6'd23 || idx == 6'd42)) begin
          reply(8'h00); logcmd(idx, arg, 1, 8'h00, 0, 0);
        end else if (a) begin
          reply(8'h04); logcmd(idx, arg, 1, 8'h04, 0, 0);
        end else begin
          case (idx)
            6'd9, 6'd10: begin
              reply(8'h00); put(8'hFF); put(8'hFF); put(8'hFE); crc = 0;
              for (i = 0; i < 16; i = i + 1) begin put(idx == 6'd9 ? csd[i] : cid[i]); crc = crc16_b(crc, idx == 6'd9 ? csd[i] : cid[i]); end
              put(crc[15:8]); put(crc[7:0]); logcmd(idx, arg, 1, 8'h00, 0, 0);
            end
            6'd12: begin
              // the stuff byte, then R1b with two bytes of busy
              olen = 0; opos = 0; put(8'hFF); put(8'h00); put(8'h00); put(8'h00); bend = 4; logcmd(idx, arg, 1, 8'h00, 0, 0);
            end
            6'd13: begin reply(8'h00); put(8'h00); logcmd(idx, arg, 2, 8'h00, 8'h00, 0); end
            6'd16: begin
              e = (arg >= 1 && arg <= 512) ? 8'h00 : 8'h40;
              if (e == 0 && hc == 0) blen = arg;
              reply(e); logcmd(idx, arg, 1, e, 0, 0);
              if (hc == 0 && arg != 512) begin ms = "a block length other than 512 on an SDSC card"; warn; end
            end
            6'd17, 6'd18: begin
              e = addr_err(arg, hc != 0 ? 512 : blen);
              reply(e); logcmd(idx, arg, 1, e, 0, 0);
              if (e == 0) begin raddr = arg; send_block(arg); rdm = (idx == 6'd18); end
            end
            6'd24, 6'd25: begin
              e = (hc == 0 && blen != 512) ? 8'h40 : addr_err(arg, 512);
              reply(e); logcmd(idx, arg, 1, e, 0, 0);
              if (e == 0) begin wblk = (hc != 0) ? arg : arg >> 9; wmulti = (idx == 6'd25); rx = RX_TOKEN; end
            end
            default: begin reply(8'h04); logcmd(idx, arg, 1, 8'h04, 0, 0); end
          endcase
        end
      end
    end
  endtask

  // a whole data block from the host: into the journal, then the data response and eight bytes of busy
  task end_write;
    reg [7:0] resp;
    begin
      sum = 0; for (i = 0; i < 512; i = i + 1) sum = sum + wb[i];
      if (jf == 0 || jn >= JMAX || wblk >= capb) begin
        resp = 8'h0D;
        if (wblk >= capb) begin ms = "a multiple-block write ran past the end of the card: write error"; warn; end
        else begin ms = "the journal is full (32 MiB of written blocks) or cannot be written: write error"; warn; end
      end else begin
        resp = 8'h05;
        if ($fseek(jf, 0, 2) != 0) ioerr = 1;
        $fwrite(jf, "%c%c%c%c", wblk[31:24], wblk[23:16], wblk[15:8], wblk[7:0]);
        for (i = 0; i < 512; i = i + 1) $fwrite(jf, "%c", wb[i]);
        $fflush(jf);
        jtab[jn] = wblk; jn = jn + 1;
        if (ioerr != 0) begin ioerr = 0; begin ms = "a seek in the journal failed; the block may be lost"; warn; end end
      end
      logblk(1, wblk, sum, resp, 0, 512);
      olen = 0; opos = 0; put(resp); for (i = 0; i < 8; i = i + 1) put(8'h00); bend = 9;
      if (wmulti && resp == 8'h05) begin wblk = wblk + 1; rx = RX_TOKEN; end else rx = RX_CMD;
    end
  endtask

  // one whole byte from the host
  task on_byte(input [7:0] b);
    begin
      case (rx)
        RX_DATA: begin
          if (wn < 512) wb[wn] = b;
          wn = wn + 1;
          if (wn == 514) end_write;
        end
        RX_TOKEN: begin
          if (b[7:6] == 2'b01) begin rx = RX_CMD; cb[0] = b; cn = 1; end
          else if ((b == 8'hFE && !wmulti) || (b == 8'hFC && wmulti)) begin rx = RX_DATA; wn = 0; end
          else if (b == 8'hFD && wmulti) begin
            rx = RX_CMD; olen = 0; opos = 0; put(8'hFF); put(8'h00); put(8'h00); bend = 3;
            if (lf != 0 && nl + ncard < LOGMAX) begin if (p13 > 0) flush13; $fwrite(lf, "%0d\tstop\n", tps(0)); $fflush(lf); nl = nl + 1; room; end
          end
        end
        default: begin
          if (cn == 0) begin
            if (b[7:6] == 2'b01) begin
              if (opos < bend && spi) begin ms = "a command while the card is busy"; warn; end
              cb[0] = b; cn = 1;
            end
          end else begin
            cb[cn] = b; cn = cn + 1;
            if (cn == 6) begin cn = 0; do_cmd; end
          end
        end
      endcase
    end
  endtask

  always @(negedge cs) nfall = nfall + 1;
  // card inserted or removed (the value at time 0 is the start, not an event: the Verilator programs set it from the stimulus at time 0)
  always @(ins) begin
    if (ins_seen != -1 && $realtime > 0.0 && (ins != 0) != (ins_seen != 0) && lf != 0 && nl + ncard < LOGMAX) begin
      $fwrite(lf, "%0d\tcard\t%0s\n", tps(0), (ins != 0) ? "inserted" : "removed"); $fflush(lf); ncard = ncard + 1;
    end
    ins_seen = (ins != 0) ? 1 : 0;
  end

  reg ins_was = 1'b0, ins_init = 1'b0;
  always @(posedge sck) begin
    // a card put in (or the first edge): power-up in SD mode
    if (!ins_init || (ins != 0) != ins_was) begin
      ins_init = 1'b1; ins_was = (ins != 0);
      spi = 1'b0; idle = 1'b1; ready = 1'b0; cmd8 = 1'b0; app = 1'b0; first = 1'b1; pre = 0; w74 = 1'b0; w400 = 1'b0; whcs = 1'b0;
      rx = RX_CMD; cn = 0; olen = 0; opos = 0; bend = 0; rdm = 1'b0; nxt = 8'hFF; tlast = -1.0;
    end
    if (ins != 0) begin
      if (nfall != nfall_seen) begin nfall_seen = nfall; bitn = 0; end
      if (!ready) begin
        // 400 kHz: 2500 ns a period ($realtime is in ns; 1 % of tolerance)
        if (tlast >= 0.0 && !w400 && ($realtime - tlast) < 2475.0) begin
          w400 = 1'b1; begin ms = "SCK above 400 kHz before ACMD41 answered ready"; warn; end
        end
        tlast = $realtime;
      end
      if (first && cs !== 1'b0) pre = pre + 1;
      if (spi && cs !== 1'b0) begin
        // not selected: the card does not listen
      end else begin
        rb = {rb[6:0], cmd};
        bitn = bitn + 1;
        if (bitn == 8) begin
          bitn = 0;
          on_byte(rb);
          // the byte for the next slot: the reply, a read's next block, or FF
          if (opos >= olen && rdm) begin
            olen = 0; opos = 0; bend = 0;
            raddr = (hc != 0) ? raddr + 1 : raddr + blen;
            if (addr_err(raddr, hc != 0 ? 512 : blen) != 0) begin put(8'h08); rdm = 1'b0; end   // data error token: out of range (7.3.3.3)
            else send_block(raddr);
          end
          if (opos < olen) begin nxt = ob[opos]; opos = opos + 1; end else nxt = 8'hFF;
        end
      end
    end
  end
  always @(negedge sck) begin
    if (bitn == 0) osr = nxt; else osr = {osr[6:0], 1'b1};
  end
endmodule
