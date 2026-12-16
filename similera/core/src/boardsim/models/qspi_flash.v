// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The Nexys A7's Quad-SPI flash (report 67): an S25FL128S (EHPLC, hybrid sectors) or an S25FL127S, after Infineon's datasheets 001-98283 Rev. *T
// and 001-98282 Rev. *K (section and table numbers in report 67 section 2.2). No delays: it runs on the edges of its clock (CCLK, which the
// STARTUPE2 model writes in board runs), so the same text runs in Icarus, Verilator's timing testbench and the fast path. Inputs are sampled on
// the rising edge, outputs change on the falling edge through non-blocking assignments (modes 0 and 3). A program or erase takes time by the
// clock of the simulation: `busy_until` is compared with $time when a command starts and when a status register is read.
// Settings: parameters, or (PLUS = 1, board runs) plusargs: +similera_qspi_base=<16 MiB image> (none: blank), +similera_qspi_chip=<0 128S,
// 1 127S>, +similera_qspi_timing=<0 scaled, 1 datasheet>, +similera_qspi_sr1=<hex>, +similera_qspi_cr1=<hex>, +similera_qspi_sr2=<hex>,
// +similera_qspi_bitend=<bytes of the configuration bitstream>. The base image is opened read-only; programs and erases go to the journal JNL
// (records 'P' page, 'E' erase, 'R' registers; little-endian; report 67 section 3.4), flushed after each one. Every event goes to the log LOG,
// one line each: the time in ps, a tab, the event. Every $fseek result is used (Verilator 5.053 drops a $fseek whose result is not read).
// Not modelled (warned once per instruction and ignored): DDR reads, suspend and resume, OTP, ECC, AutoBoot, ASP, data learning, SFDP data.
module similera_qspi_flash_core #(parameter JNL = "board_qspi.jnl", parameter LOG = "board_qspi.log", parameter IMAGE = "", parameter integer CHIP = 0,
    parameter integer TIMING = 0, parameter [7:0] SR1_0 = 8'h00, parameter [7:0] CR1_0 = 8'h00, parameter [7:0] SR2_0 = 8'h00,
    parameter integer BITEND = 0, parameter integer PLUS = 1)
  (input wire sck, input wire csn, input wire [3:0] din, input wire [2:0] wfl, output reg [3:0] dout, output reg [3:0] doe);
  localparam integer LOGMAX = 20000;
  localparam [63:0] JMAX = 64'd268435456;
  localparam integer P_INS = 0, P_ADR = 1, P_MOD = 2, P_DUM = 3, P_DIN = 4, P_OUT = 5, P_END = 6, P_IGN = 7;
  localparam integer K_READ = 1, K_PROG = 2, K_ERASE = 3, K_SIMPLE = 4, K_REGRD = 5, K_WRR = 6, K_BRWR = 7, K_RDID = 8, K_RDMID = 9, K_RES = 10, K_SFDP = 11;
  // files and settings
  reg [8*1024-1:0] base;
  integer bf = 0, jf = 0, lf = 0, chip = CHIP, timing = TIMING, bitend = BITEND, nl = 0, ioerr = 0, c, i, k, g;
  reg [63:0] jsize = 64'd0;
  reg [31:0] v32;
  // registers, and the last values logged
  reg [7:0] sr1, cr1, sr2, bar, lsr1, lcr1, lsr2, lbar;
  // the contents: the journal's latest record of each page (file offset + 1), the erased 4 KB granules, one page in a buffer
  reg [31:0] pidx [0:65535];
  reg erased [0:4095];
  reg [7:0] pg [0:255];
  integer pgn = -1;
  // an operation in progress (busy), or WIP held by P_ERR / E_ERR (errh)
  reg busy = 1'b0, errh = 1'b0;
  reg [63:0] bend = 64'd0;
  reg [7:0] bop = 8'h00;
  reg [23:0] badr = 24'd0;
  // the frame (CS# low)
  reg fr = 1'b0, hold = 1'b0, cont = 1'b0, contf = 1'b0, brac = 1'b0, bracn = 1'b0;
  integer sb = 0, ph = 0, nb = 0, aw = 1, abits = 0, mcyc = 0, dcyc = 0, dw = 1, kind = 0, extra = 0, ibits = 0, inn = 0, obit = 0, on = 0, oidx = 0;
  reg [7:0] op = 8'h00, cop = 8'h00, modeb = 8'h00, osr = 8'h00, ib = 8'h00, lastout = 8'h00, pofs = 8'h00;
  reg [31:0] sh = 32'd0, osum = 32'd0;
  reg [23:0] adr = 24'd0, adr0 = 24'd0;
  reg [3:0] doe_s = 4'b0000;
  reg [7:0] pd [0:255];
  reg pm [0:255];
  reg [7:0] wb [0:3];
  reg [8*8-1:0] nm;
  // the folded status reads
  integer fcnt = 0;
  reg [7:0] fop = 8'h00, fval = 8'h00;
  reg [63:0] ft = 64'd0, tlast = 64'd0, tnow;
  // warnings given once
  reg w50 = 1'b0, wbpp = 1'b0, wber = 1'b0, wsf = 1'b0, tl_ok = 1'b0;
  reg [3:0] wcon = 4'b0000;
  reg [255:0] wun = 256'd0;
  reg [8*200-1:0] wbuf, ms;

  initial begin dout = 4'b0000; doe = 4'b0000; end

  function [63:0] tps(input integer dummy);
    tps = $realtime * 1000.0;
  endfunction

  // ---------------------------------------------------------------- the log (every line flushed)
  task room;
    begin
      if (nl == LOGMAX) begin $fwrite(lf, "%0d\tlog full\n", tps(0)); $fflush(lf); nl = nl + 1; end
    end
  endtask
  task fold_flush;
    begin
      if (fcnt > 0 && lf != 0 && nl < LOGMAX) begin
        case (fop)
          8'h05: $fwrite(lf, "%0d\tcmd 05h - rdsr1 %02hh", ft, fval);
          8'h07: $fwrite(lf, "%0d\tcmd 07h - rdsr2 %02hh", ft, fval);
          8'h35: $fwrite(lf, "%0d\tcmd 35h - rdcr %02hh", ft, fval);
          default: $fwrite(lf, "%0d\tcmd 16h - brrd %02hh", ft, fval);
        endcase
        if (fcnt > 1) $fwrite(lf, " x%0d", fcnt);
        $fwrite(lf, "\n"); $fflush(lf); nl = nl + 1; room;
      end
      fcnt = 0;
    end
  endtask
  // the text of `warn` and `not_done` is in `ms`, set by the caller (a wide task input costs on every call of the inlined block in Verilator; report 69 section 8)
  task warn;
    begin
      $display("SIMILERA qspi: %0s (at %0d ps)", ms, tps(0));
      if (lf != 0 && nl < LOGMAX) begin fold_flush; $fwrite(lf, "%0d\twarn %0s\n", tps(0), ms); $fflush(lf); nl = nl + 1; room; end
    end
  endtask
  // a register change: an 'R' record in the journal and a `reg` line, at time t
  task regchg(input [63:0] t);
    begin
      if (sr1 != lsr1 || cr1 != lcr1 || sr2 != lsr2 || bar != lbar) begin
        lsr1 = sr1; lcr1 = cr1; lsr2 = sr2; lbar = bar;
        if (jf != 0) begin
          if ($fseek(jf, 0, 2) != 0) ioerr = 1;
          $fwrite(jf, "R"); jt(t); $fwrite(jf, "%c%c%c%c", sr1, cr1, sr2, bar); $fflush(jf);
          jsize = jsize + 13;
        end
        if (lf != 0 && nl < LOGMAX) begin fold_flush; $fwrite(lf, "%0d\treg sr1 %02hh cr1 %02hh sr2 %02hh bar %02hh\n", t, sr1, cr1, sr2, bar); $fflush(lf); nl = nl + 1; room; end
      end
    end
  endtask
  task jt(input [63:0] t);
    begin $fwrite(jf, "%c%c%c%c%c%c%c%c", t[7:0], t[15:8], t[23:16], t[31:24], t[39:32], t[47:40], t[55:48], t[63:56]); end
  endtask
  task j32(input [31:0] v);
    begin $fwrite(jf, "%c%c%c%c", v[7:0], v[15:8], v[23:16], v[31:24]); end
  endtask

  // ---------------------------------------------------------------- the chip's data
  // the ID-CFI space (128S Tables 56-60, 127S Tables 53-59); the model bytes 06h/07h are "00" [I]; reserved bytes 08h-0Fh read 00h [I]
  function [7:0] idb(input integer a);
    begin
      case (a)
        8'h00: idb = 8'h01; 8'h01: idb = 8'h20; 8'h02: idb = 8'h18; 8'h03: idb = 8'h4D; 8'h04: idb = 8'h01; 8'h05: idb = 8'h80;
        8'h06: idb = 8'h30; 8'h07: idb = 8'h30;
        8'h10: idb = 8'h51; 8'h11: idb = 8'h52; 8'h12: idb = 8'h59; 8'h13: idb = 8'h02; 8'h14: idb = 8'h00; 8'h15: idb = 8'h40; 8'h16: idb = 8'h00;
        8'h17: idb = 8'h53; 8'h18: idb = 8'h46; 8'h19: idb = 8'h51; 8'h1A: idb = 8'h00; 8'h1B: idb = 8'h27; 8'h1C: idb = 8'h36; 8'h1D: idb = 8'h00;
        8'h1E: idb = 8'h00; 8'h1F: idb = 8'h06; 8'h20: idb = (chip == 1) ? 8'h0A : 8'h08; 8'h21: idb = 8'h08; 8'h22: idb = 8'h0F; 8'h23: idb = 8'h02;
        8'h24: idb = 8'h02; 8'h25: idb = 8'h03; 8'h26: idb = 8'h03;
        8'h27: idb = 8'h18; 8'h28: idb = 8'h02; 8'h29: idb = 8'h01; 8'h2A: idb = 8'h08; 8'h2B: idb = 8'h00; 8'h2C: idb = 8'h02;
        8'h2D: idb = (chip == 1) ? 8'h0F : 8'h1F; 8'h2E: idb = 8'h00; 8'h2F: idb = 8'h10; 8'h30: idb = 8'h00;
        8'h31: idb = (chip == 1) ? 8'hFE : 8'hFD; 8'h32: idb = 8'h00; 8'h33: idb = 8'h00; 8'h34: idb = 8'h01;
        8'h40: idb = 8'h50; 8'h41: idb = 8'h52; 8'h42: idb = 8'h49; 8'h43: idb = 8'h31; 8'h44: idb = 8'h33; 8'h45: idb = 8'h21; 8'h46: idb = 8'h02;
        8'h47: idb = 8'h01; 8'h48: idb = 8'h00; 8'h49: idb = 8'h08; 8'h4A: idb = 8'h00; 8'h4B: idb = 8'h01; 8'h4C: idb = 8'h03; 8'h4D: idb = 8'h00;
        8'h4E: idb = 8'h00; 8'h4F: idb = 8'h07; 8'h50: idb = 8'h01;
        default: idb = (a >= 8'h08 && a <= 8'h0F) ? 8'h00 : 8'hFF;
      endcase
    end
  endfunction
  // block protection (Tables 44/45, 34/35): BP2-0 from the top (TBPROT = 0) or the bottom
  function prot(input [23:0] a);
    integer size;
    begin
      if (sr1[4:2] == 3'd0) prot = 1'b0;
      else if (sr1[4:2] == 3'd7) prot = 1'b1;
      else begin
        size = 262144 << (sr1[4:2] - 1);
        prot = cr1[5] ? (a < size) : (a >= 16777216 - size);
      end
    end
  endfunction
  // a 4 KB parameter sector (128S: 32 of them, 127S: 16; at the bottom, or the top with TBPARM = 1)
  function isparam(input [23:0] a);
    integer n;
    begin
      n = (chip == 1) ? 65536 : 131072;
      isparam = cr1[2] ? (a >= 16777216 - n) : (a < n);
    end
  endfunction
  // the time of an operation in ps: scaled (datasheet typical / 100) or datasheet typical
  function [63:0] tdur(input [7:0] o);
    reg [63:0] t;
    begin
      case (o)
        8'h02, 8'h12, 8'h32, 8'h38, 8'h34: t = (chip == 1) ? 64'd3950000 : 64'd2500000;
        8'h60, 8'hC7: t = (chip == 1) ? 64'd350000000000 : 64'd330000000000;
        8'h01: t = (chip == 1) ? 64'd1300000000 : 64'd1400000000;
        default: t = 64'd1300000000;
      endcase
      tdur = (timing != 0) ? t * 100 : t;
    end
  endfunction

  // ---------------------------------------------------------------- contents
  task fetch(input [15:0] p);
    begin
      if (pgn != p) begin
        if (pidx[p] != 0) begin
          if ($fseek(jf, pidx[p] - 1 + 13, 0) != 0) ioerr = 1;
          for (i = 0; i < 256; i = i + 1) begin c = $fgetc(jf); pg[i] = (c < 0) ? 8'hFF : c[7:0]; end
        end else if (erased[p >> 4] || bf == 0) begin
          for (i = 0; i < 256; i = i + 1) pg[i] = 8'hFF;
        end else begin
          if ($fseek(bf, {p, 8'h00}, 0) != 0) ioerr = 1;
          for (i = 0; i < 256; i = i + 1) begin c = $fgetc(bf); pg[i] = (c < 0) ? 8'hFF : c[7:0]; end
        end
        pgn = p;
        if (ioerr != 0) begin ioerr = 0; begin ms = "a seek in the flash image or the journal failed; the page may be wrong"; warn; end end
      end
    end
  endtask
  task start_op(input [7:0] o, input [23:0] a);
    begin
      busy = 1'b1; bend = tnow + tdur(o); bop = o; badr = a; sr1[0] = 1'b1; regchg(tnow);
    end
  endtask
  // an operation whose time is up: WIP and WEL fall, `done` at its end time
  task settle;
    begin
      tnow = tps(0);
      if (busy && tnow >= bend) begin
        busy = 1'b0; sr1[0] = 1'b0; sr1[1] = 1'b0;
        if (lf != 0 && nl < LOGMAX) begin fold_flush; $fwrite(lf, "%0d\tdone %0s %06hh\n", bend, opname(bop), badr); $fflush(lf); nl = nl + 1; room; end
        regchg(bend);
      end
    end
  endtask
  function [8*4-1:0] opname(input [7:0] o);
    case (o)
      8'h02, 8'h12: opname = "pp"; 8'h32, 8'h38, 8'h34: opname = "qpp"; 8'h20, 8'h21: opname = "p4e"; 8'hD8, 8'hDC: opname = "se";
      8'h60, 8'hC7: opname = "be"; default: opname = "wrr";
    endcase
  endfunction

  // ---------------------------------------------------------------- start
  initial begin
    base = 0;
    if (PLUS != 0) begin
      if (!$value$plusargs("similera_qspi_base=%s", base)) base = 0;
      if (!$value$plusargs("similera_qspi_chip=%d", chip)) chip = CHIP;
      if (!$value$plusargs("similera_qspi_timing=%d", timing)) timing = TIMING;
      if (!$value$plusargs("similera_qspi_sr1=%h", v32)) v32 = SR1_0; sr1 = v32[7:0];
      if (!$value$plusargs("similera_qspi_cr1=%h", v32)) v32 = CR1_0; cr1 = v32[7:0];
      if (!$value$plusargs("similera_qspi_sr2=%h", v32)) v32 = SR2_0; sr2 = v32[7:0];
      if (!$value$plusargs("similera_qspi_bitend=%d", bitend)) bitend = BITEND;
    end else begin
      base = IMAGE; sr1 = SR1_0; cr1 = CR1_0; sr2 = SR2_0;
    end
    // volatile bits at power-up (section 3.3.8): WEL, WIP, P_ERR, E_ERR, FREEZE, BAR; BP2-0 = 111 with BPNV = 1
    sr1 = sr1 & 8'h9C; cr1 = cr1 & 8'hEE; sr2 = (chip == 1) ? (sr2 & 8'hE0) : 8'h00; bar = 8'h00;
    if (cr1[3]) sr1[4:2] = 3'b111;
    for (k = 0; k < 65536; k = k + 1) pidx[k] = 32'd0;
    for (k = 0; k < 4096; k = k + 1) erased[k] = 1'b0;
    for (k = 0; k < 256; k = k + 1) begin pd[k] = 8'hFF; pm[k] = 1'b0; end
    if (base != 0) begin bf = $fopen(base, "rb"); if (bf == 0) $display("SIMILERA qspi: cannot open the flash image %0s; the flash reads as blank", base); end
    jf = $fopen(JNL, "w+b");
    lf = $fopen(LOG, "w");
    if (jf == 0) $display("SIMILERA qspi: cannot write the journal %0s; programs and erases are refused", JNL);
    if (lf != 0) begin
      $fwrite(lf, "0\tinit chip %0s timing %0s sr1 %02hh cr1 %02hh sr2 %02hh bitend %0d\n", (chip == 1) ? "fl127s" : "fl128s", (timing != 0) ? "datasheet" : "scaled", sr1, cr1, sr2, bitend);
      $fflush(lf); nl = nl + 1;
    end
    lsr1 = ~sr1; regchg(64'd0);
  end
  // the end of the run: the folded status reads, and an operation still in progress
  final begin
    if (lf != 0 && fcnt > 0 && nl < LOGMAX) begin
      $fwrite(lf, "%0d\tcmd %02hh - %0s %02hh", ft, fop, (fop == 8'h05) ? "rdsr1" : (fop == 8'h07) ? "rdsr2" : (fop == 8'h35) ? "rdcr" : "brrd", fval);
      if (fcnt > 1) $fwrite(lf, " x%0d", fcnt);
      $fwrite(lf, "\n"); $fflush(lf);
    end
    if (lf != 0 && busy) begin
      if ($realtime * 1000.0 >= bend) $fwrite(lf, "%0d\tdone %0s %06hh\n", bend, opname(bop), badr);
      else $fwrite(lf, "%0d\tunfinished %0s %06hh\n", $realtime * 1000.0, opname(bop), badr);
      $fflush(lf);
    end
  end

  // ---------------------------------------------------------------- commands
  // what an instruction is (report 67 section 3.3.2); checks; the first phase
  task decode;
    reg ok, quadreq, wenreq, okbusy, a4, unm;
    begin
      ok = 1'b1; quadreq = 1'b0; wenreq = 1'b0; okbusy = 1'b0; a4 = 1'b0; unm = 1'b0;
      aw = 1; abits = 0; mcyc = 0; dcyc = 0; dw = 1; kind = 0; nm = "";
      case (op)
        8'h03, 8'h13: begin kind = K_READ; nm = "read"; a4 = (op == 8'h13); end
        8'h0B, 8'h0C: begin kind = K_READ; nm = "fast"; a4 = (op == 8'h0C); dcyc = (cr1[7:6] == 2'b11) ? 0 : 8; end
        8'h3B, 8'h3C: begin kind = K_READ; nm = "dor"; a4 = (op == 8'h3C); dcyc = (cr1[7:6] == 2'b11) ? 0 : 8; dw = 2; end
        8'h6B, 8'h6C: begin kind = K_READ; nm = "qor"; a4 = (op == 8'h6C); dcyc = (cr1[7:6] == 2'b11) ? 0 : 8; dw = 4; quadreq = 1'b1; end
        8'hBB, 8'hBC: begin
          kind = K_READ; nm = "dior"; a4 = (op == 8'hBC); aw = 2; dw = 2; mcyc = 4;
          case (cr1[7:6]) 2'b11: dcyc = 0; 2'b00: dcyc = (chip == 1) ? 4 : 0; 2'b01: dcyc = 1; default: dcyc = 2; endcase
        end
        8'hEB, 8'hEC: begin
          kind = K_READ; nm = "qior"; a4 = (op == 8'hEC); aw = 4; dw = 4; mcyc = 2; quadreq = 1'b1;
          case (cr1[7:6]) 2'b11: dcyc = 1; 2'b10: dcyc = 5; default: dcyc = 4; endcase
        end
        8'h02, 8'h12: begin kind = K_PROG; nm = "pp"; a4 = (op == 8'h12); wenreq = 1'b1; end
        8'h32, 8'h38, 8'h34: begin kind = K_PROG; nm = "qpp"; a4 = (op == 8'h34); dw = 4; quadreq = 1'b1; wenreq = 1'b1; end
        8'h20, 8'h21: begin kind = K_ERASE; nm = "p4e"; a4 = (op == 8'h21); wenreq = 1'b1; end
        8'hD8, 8'hDC: begin kind = K_ERASE; nm = "se"; a4 = (op == 8'hDC); wenreq = 1'b1; end
        8'h60, 8'hC7: begin kind = K_ERASE; nm = "be"; wenreq = 1'b1; end
        8'h06: begin kind = K_SIMPLE; nm = "wren"; end
        8'h04: begin kind = K_SIMPLE; nm = "wrdi"; end
        8'h30: begin kind = K_SIMPLE; nm = "clsr"; okbusy = 1'b1; end
        8'hF0: begin kind = K_SIMPLE; nm = "reset"; okbusy = 1'b1; end
        8'hFF: begin kind = K_SIMPLE; nm = "mbr"; end
        8'hB9: begin kind = K_SIMPLE; nm = "brac"; end
        8'h05: begin kind = K_REGRD; nm = "rdsr1"; okbusy = 1'b1; end
        8'h07: begin kind = K_REGRD; nm = "rdsr2"; okbusy = 1'b1; end
        8'h35: begin kind = K_REGRD; nm = "rdcr"; okbusy = 1'b1; end
        8'h16: begin kind = K_REGRD; nm = "brrd"; end
        8'h01: if (brac) begin kind = K_BRWR; nm = "brwr"; end else begin kind = K_WRR; nm = "wrr"; wenreq = 1'b1; end
        8'h17: begin kind = K_BRWR; nm = "brwr"; end
        8'h9F: begin kind = K_RDID; nm = "rdid"; end
        8'h90: begin kind = K_RDMID; nm = "read_id"; abits = 24; end
        8'hAB: begin kind = K_RES; nm = "res"; abits = 24; end
        8'h5A: if (chip == 1) begin kind = K_SFDP; nm = "rsfdp"; abits = 24; dcyc = 8; end else ok = 1'b0;
        8'h0D, 8'h0E, 8'hBD, 8'hBE, 8'hED, 8'hEE, 8'h41, 8'h43, 8'h4A: if (chip == 1) ok = 1'b0; else begin unm = 1'b1; nm = "ddr/dlp"; end
        8'h85, 8'h8A, 8'h75, 8'h7A: begin unm = 1'b1; nm = "suspend"; end
        8'h42, 8'h4B: begin unm = 1'b1; nm = "otp"; end
        8'h18: begin unm = 1'b1; nm = "eccrd"; end
        8'h14, 8'h15: begin unm = 1'b1; nm = "autoboot"; end
        8'h2B, 8'h2F, 8'hE0, 8'hE1, 8'hE2, 8'hE3, 8'hE4, 8'hA6, 8'hA7, 8'hE7, 8'hE8, 8'hE9: begin unm = 1'b1; nm = "asp"; end
        default: ok = 1'b0;
      endcase
      if (kind == K_READ || kind == K_PROG || (kind == K_ERASE && op != 8'h60 && op != 8'hC7)) abits = (a4 || bar[7]) ? 32 : 24;
      bracn = 1'b0;
      if (!ok) begin
        $sformat(wbuf, "instruction %02hh is not a command of the %0s; ignored", op, (chip == 1) ? "S25FL127S" : "S25FL128S");
        begin ms = wbuf; warn; end ph = P_IGN;
      end else if (unm) begin
        if (!wun[op]) begin wun[op] = 1'b1; $sformat(wbuf, "%0s (%02hh) is not modelled; ignored", nm, op); begin ms = wbuf; warn; end end
        ph = P_IGN;
      end else if (sr1[0] && !okbusy && !(op == 8'h04 && errh && !busy)) begin
        $sformat(wbuf, "busy (WIP = 1): %0s ignored", nm); begin ms = wbuf; warn; end ph = P_IGN;
      end else if (quadreq && !cr1[1]) begin
        $sformat(wbuf, "QUAD = 0: %0s ignored", nm); begin ms = wbuf; warn; end ph = P_IGN;
      end else if (wenreq && !sr1[1]) begin
        $sformat(wbuf, "WEL = 0 (no WREN before it): %0s ignored", nm); begin ms = wbuf; warn; end ph = P_IGN;
      end else begin
        nb = 0; sh = 32'd0;
        if (abits > 0) ph = P_ADR;
        else if (kind == K_REGRD || kind == K_RDID) ph = P_OUT;
        else if (kind == K_WRR || kind == K_BRWR) begin ph = P_DIN; dw = 1; end
        else ph = P_END;
        if (op == 8'hB9) bracn = 1'b1;
      end
    end
  endtask
  // the address is in: mode, dummy, data
  task after_addr;
    begin
      adr = sh[23:0]; adr0 = adr; nb = 0; sh = 32'd0;
      if (kind == K_PROG) begin ph = P_DIN; pofs = adr[7:0]; for (k = 0; k < 256; k = k + 1) pm[k] = 1'b0; end
      else if (kind == K_ERASE) ph = P_END;
      else if (mcyc > 0) ph = P_MOD;
      else if (dcyc > 0) ph = P_DUM;
      else ph = P_OUT;
      if (kind == K_RDMID) oidx = adr[0];
    end
  endtask
  task begin_frame;
    begin
      fr = 1'b1; settle; nb = 0; sh = 32'd0; on = 0; sb = 0; osum = 32'd0; obit = 0; inn = 0; ibits = 0; extra = 0; oidx = 0; hold = 1'b0;
      if (cont) begin
        // continuous read (mode byte Axh): no instruction, the address first
        contf = 1'b1; op = cop; decode; if (ph != P_ADR) cont = 1'b0;
      end else begin contf = 1'b0; ph = P_INS; aw = 1; kind = 0; end
    end
  endtask
  // the next byte out
  task next_byte;
    begin
      case (kind)
        K_READ: begin fetch(adr[23:8]); osr = pg[adr[7:0]]; adr = adr + 24'd1; end
        K_REGRD: begin
          if (op == 8'h05) settle;
          case (op) 8'h05: osr = sr1; 8'h07: osr = sr2; 8'h35: osr = cr1; default: osr = bar; endcase
        end
        K_RDID: begin osr = idb(oidx); oidx = oidx + 1; end
        K_RDMID: begin osr = oidx[0] ? 8'h17 : 8'h01; oidx = oidx + 1; end
        K_RES: osr = 8'h17;
        default: osr = 8'hFF;
      endcase
    end
  endtask

  // ---------------------------------------------------------------- operations at the rise of CS#
  task log_cmd(input integer withaddr, input integer n, input integer withsum);
    begin
      if (lf != 0 && nl < LOGMAX) begin
        fold_flush;
        if (withaddr != 0) begin $fwrite(lf, "%0d\tcmd %02hh %06hh %0s", tnow, op, adr0, nm); if (contf) $fwrite(lf, ".cont"); end
        else $fwrite(lf, "%0d\tcmd %02hh - %0s", tnow, op, nm);
        if (n >= 0) $fwrite(lf, " %0d", n);
        if (withsum != 0) $fwrite(lf, " sum %08h", osum);
        $fwrite(lf, "\n"); $fflush(lf); nl = nl + 1; room;
      end
    end
  endtask
  task not_done;
    begin $sformat(wbuf, "CS# rose %0s: %0s not done", ms, nm); ms = wbuf; warn; end
  endtask
  task do_reset;
    begin
      if (busy) begin
        busy = 1'b0;
        $sformat(wbuf, "RESET during %0s: the operation is taken as finished", opname(bop)); begin ms = wbuf; warn; end
      end
      errh = 1'b0; sr1[0] = 1'b0; sr1[1] = 1'b0; sr1[6] = 1'b0; sr1[5] = 1'b0;
      if (cr1[3] && !cr1[0]) sr1[4:2] = 3'b111;
      bar = 8'h00; cont = 1'b0; bracn = 1'b0;
    end
  endtask
  task bit_warn(input integer er, input [23:0] a);
    reg [23:0] last;
    begin
      last = bitend - 1;
      if (bitend > 0 && a < bitend && !(er ? wber : wbpp)) begin
        if (er) wber = 1'b1; else wbpp = 1'b1;
        $sformat(wbuf, "this %0s is inside the configuration bitstream area (000000h-%06hh)", nm, last); begin ms = wbuf; warn; end
      end
    end
  endtask
  task do_erase;
    reg [23:0] a0;
    integer len;
    begin
      if (op == 8'h60 || op == 8'hC7) begin a0 = 24'd0; len = 16777216; end
      else if (op == 8'h20 || op == 8'h21) begin a0 = {adr[23:12], 12'h000}; len = 4096; end
      else begin a0 = {adr[23:16], 16'h0000}; len = 65536; end
      if ((op == 8'h20 || op == 8'h21) && !isparam(adr)) begin
        $sformat(wbuf, "P4E at %06hh: not a 4 KB parameter sector; not done", adr); begin ms = wbuf; warn; end
      end else if ((op == 8'h60 || op == 8'hC7) && sr1[4:2] != 3'd0) begin
        $sformat(wbuf, "BE not done: BP2-0 = %0d (block protection on)", sr1[4:2]); begin ms = wbuf; warn; end
      end else if (prot(a0) || prot(a0 + len - 1)) begin
        sr1[5] = 1'b1; sr1[0] = 1'b1; errh = 1'b1; regchg(tnow);
        $sformat(wbuf, "%0s at %06hh: the sector is protected (BP2-0 = %0d): E_ERR", nm, a0, sr1[4:2]); begin ms = wbuf; warn; end
      end else if (jf == 0 || jsize + 17 > JMAX) begin
        begin ms = "the journal is full (256 MiB) or cannot be written: the erase is refused"; warn; end
      end else begin
        bit_warn(1, a0);
        if ($fseek(jf, 0, 2) != 0) ioerr = 1;
        $fwrite(jf, "E"); jt(tnow); j32({8'h00, a0}); j32(len); $fflush(jf); jsize = jsize + 17;
        for (g = a0 >> 12; g < (a0 + len) / 4096; g = g + 1) erased[g] = 1'b1;
        for (g = a0 >> 8; g < (a0 + len) / 256; g = g + 1) pidx[g] = 32'd0;
        pgn = -1;
        start_op(op, a0);
      end
    end
  endtask
  task do_prog;
    reg [15:0] p;
    reg nz;
    begin
      p = adr0[23:8];
      if (prot(adr0)) begin
        sr1[6] = 1'b1; sr1[0] = 1'b1; errh = 1'b1; regchg(tnow);
        $sformat(wbuf, "%0s at %06hh: the page is protected (BP2-0 = %0d): P_ERR", nm, adr0, sr1[4:2]); begin ms = wbuf; warn; end
      end else if (jf == 0 || jsize + 269 > JMAX) begin
        if (lf != 0 && nl < LOGMAX) begin fold_flush; $fwrite(lf, "%0d\tjournal full\n", tnow); $fflush(lf); nl = nl + 1; room; end
        begin ms = "the journal is full (256 MiB) or cannot be written: the program is refused"; warn; end
      end else begin
        bit_warn(0, adr0);
        fetch(p); nz = 1'b0;
        for (k = 0; k < 256; k = k + 1) if (pm[k]) begin if ((pd[k] & ~pg[k]) != 8'h00) nz = 1'b1; pg[k] = pg[k] & pd[k]; end
        if ($fseek(jf, 0, 2) != 0) ioerr = 1;
        $fwrite(jf, "P"); jt(tnow); j32({16'h0000, p});
        for (k = 0; k < 256; k = k + 1) $fwrite(jf, "%c", pg[k]);
        $fflush(jf);
        pidx[p] = jsize[31:0] + 1; jsize = jsize + 269;
        if (nz) begin $sformat(wbuf, "program without erase at %06hh: the stored bytes are the AND of old and new", adr0); begin ms = wbuf; warn; end end
        start_op(op, adr0);
      end
    end
  endtask
  task do_wrr;
    reg [7:0] n1, nc, n2;
    begin
      if (cr1[1] && inn == 1) begin ms = "WRR with 8 data bits while QUAD = 1: not done (only the 16-bit form)"; warn; end
      else if (inn > 3 || (inn == 3 && chip != 1)) begin $sformat(wbuf, "WRR with %0d data bytes: not done", inn); begin ms = wbuf; warn; end end
      else if (sr1[7] && !cr1[1] && din[2] === 1'b0) begin ms = "WRR rejected: SRWD = 1 and WP# low"; warn; end
      else begin
        n1 = wb[0]; nc = (inn >= 2) ? wb[1] : cr1; n2 = (inn == 3) ? wb[2] : sr2;
        if ((cr1 & ~nc & 8'h2C) != 8'h00 || (chip == 1 && (sr2 & ~n2 & 8'hE0) != 8'h00)) begin
          sr1[6] = 1'b1; sr1[0] = 1'b1; errh = 1'b1; regchg(tnow);
          begin ms = "WRR tries to clear a one-time (OTP) bit: P_ERR"; warn; end
        end else begin
          if (cr1[0]) begin n1[4:2] = sr1[4:2]; nc[5] = cr1[5]; end
          sr1 = {n1[7], sr1[6:5], n1[4:2], sr1[1:0]};
          cr1 = {nc[7:5], cr1[4], nc[3:1], cr1[0] | nc[0]};
          if (chip == 1) sr2 = {n2[7:5], sr2[4:0]};
          start_op(8'h01, 24'd0);
        end
      end
    end
  endtask
  task end_frame;
    begin
      tnow = tps(0);
      case (kind)
        K_READ: if (ph != P_IGN && !(contf && ph != P_OUT)) log_cmd(1, on, 1);
        K_REGRD: if (ph != P_IGN) begin
          if (on == 0) case (op) 8'h05: lastout = sr1; 8'h07: lastout = sr2; 8'h35: lastout = cr1; default: lastout = bar; endcase
          if (fcnt > 0 && fop == op && fval == lastout) fcnt = fcnt + 1;
          else begin fold_flush; fop = op; fval = lastout; fcnt = 1; ft = tnow; end
        end
        K_RDID, K_RDMID, K_RES, K_SFDP: if (ph != P_IGN) begin
          log_cmd(kind == K_RDMID || kind == K_SFDP, on, 0);
          if (kind == K_SFDP && !wsf) begin wsf = 1'b1; begin ms = "SFDP data not modelled: RSFDP reads FFh"; warn; end end
        end
        K_SIMPLE: if (ph != P_IGN) begin
          log_cmd(0, -1, 0);
          if (ph != P_END || extra != 0) begin ms = "off an 8-clock boundary"; not_done; end
          else case (op)
            8'h06: sr1[1] = 1'b1;
            8'h04: sr1[1] = 1'b0;
            8'h30: begin sr1[6] = 1'b0; sr1[5] = 1'b0; if (errh) begin errh = 1'b0; sr1[0] = 1'b0; end end
            8'hF0: do_reset;
            8'hFF: cont = 1'b0;
            default: ;
          endcase
          regchg(tnow);
        end
        K_ERASE: if (ph != P_IGN) begin
          log_cmd(op != 8'h60 && op != 8'hC7, -1, 0);
          if (ph == P_ADR) begin ms = "before the address was complete"; not_done; end
          else if (extra != 0) begin ms = "off an 8-clock boundary"; not_done; end
          else do_erase;
        end
        K_PROG: if (ph != P_IGN) begin
          log_cmd(1, inn, 0);
          if (ph == P_ADR) begin ms = "before the address was complete"; not_done; end
          else if (inn == 0) begin ms = "with no data"; not_done; end
          else if (ibits % 8 != 0) begin ms = "off an 8-clock boundary"; not_done; end
          else do_prog;
        end
        K_WRR: if (ph != P_IGN) begin
          log_cmd(0, inn, 0);
          if (inn == 0 || ibits % 8 != 0) begin ms = "off an 8-clock boundary"; not_done; end
          else do_wrr;
        end
        K_BRWR: if (ph != P_IGN) begin
          log_cmd(0, inn, 0);
          if (inn != 1 || ibits != 8) begin ms = "off an 8-clock boundary"; not_done; end
          else begin bar = wb[0] & 8'h81; regchg(tnow); end
        end
        default: begin
          // a frame cut short in continuous mode, or an instruction shorter than 8 clocks: continuous mode ends (MBR, report 67 section 2.2)
          if (contf || (ph == P_INS && nb > 0)) begin
            if (contf) begin op = 8'hFF; nm = "mbr"; log_cmd(0, -1, 0); end
            cont = 1'b0;
          end
        end
      endcase
      // a continuous frame that ends before its data (MBR: FFh for 8 clocks, or cut short): continuous mode ends
      if (contf && kind == K_READ && ph != P_OUT && ph != P_IGN) begin op = 8'hFF; nm = "mbr"; log_cmd(0, -1, 0); cont = 1'b0; end
      brac = bracn; bracn = 1'b0;
      fr = 1'b0; hold = 1'b0; kind = 0;
    end
  endtask

  // ---------------------------------------------------------------- the pins
  always @(negedge csn) begin_frame;
  always @(posedge csn) begin
    doe <= 4'b0000;
    if (fr) end_frame;
  end
  // HOLD# (QUAD = 0): starts and ends while SCK is low (section 3.3.5)
  always @(din[3] or sck) begin
    if (fr && csn === 1'b0 && !cr1[1] && sck === 1'b0) begin
      if (din[3] === 1'b0 && !hold) begin
        hold = 1'b1; doe_s = doe; doe <= 4'b0000;
        if (lf != 0 && nl < LOGMAX) begin fold_flush; $fwrite(lf, "%0d\thold on\n", tps(0)); $fflush(lf); nl = nl + 1; room; end
      end else if (din[3] === 1'b1 && hold) begin
        hold = 1'b0; doe <= doe_s;
        if (lf != 0 && nl < LOGMAX) begin fold_flush; $fwrite(lf, "%0d\thold off\n", tps(0)); $fflush(lf); nl = nl + 1; room; end
      end
    end
  end
  always @(posedge sck) if (csn === 1'b0 && !hold) begin
    if (!fr) begin_frame;
    tnow = tps(0);
    if (tl_ok && !w50 && tnow - tlast < 64'd20000) begin w50 = 1'b1; begin ms = "SCK above 50 MHz (the board's limit for the flash)"; warn; end end
    tlast = tnow; tl_ok = 1'b1;
    for (k = 0; k < 4; k = k + 1) if (doe[k] && din[k] !== dout[k] && !wcon[k]) begin
      wcon[k] = 1'b1; $sformat(wbuf, "the design drives DQ%0d while the flash does", k); begin ms = wbuf; warn; end
    end
    case (ph)
      P_INS: begin
        sh = {sh[30:0], din[0]}; nb = nb + 1;
        if (nb == 8) begin op = sh[7:0]; decode; end
      end
      P_ADR, P_MOD: begin
        case (aw) 1: sh = {sh[30:0], din[0]}; 2: sh = {sh[29:0], din[1:0]}; default: sh = {sh[27:0], din[3:0]}; endcase
        nb = nb + aw;
        if (ph == P_ADR && nb >= abits) after_addr;
        else if (ph == P_MOD && nb >= mcyc * aw) begin
          modeb = sh[7:0]; nb = 0; cont = (modeb[7:4] == 4'hA); cop = op;
          ph = (dcyc > 0) ? P_DUM : P_OUT;
        end
      end
      P_DUM: begin nb = nb + 1; if (nb >= dcyc) ph = P_OUT; end
      P_DIN: begin
        if (dw == 4) ib = {ib[3:0], din[3:0]}; else ib = {ib[6:0], din[0]};
        ibits = ibits + dw;
        if (ibits % 8 == 0) begin
          if (kind == K_PROG) begin pd[pofs] = ib; pm[pofs] = 1'b1; pofs = pofs + 8'd1; end
          else if (inn < 4) wb[inn] = ib;
          inn = inn + 1;
        end
      end
      // a byte counts in the log once the host has clocked all its bits (the flash starts the next one on the falling edge after)
      P_OUT: begin
        sb = sb + dw;
        if (sb >= 8) begin sb = 0; on = on + 1; osum = osum + osr; lastout = osr; end
      end
      P_END: extra = extra + 1;
      default: ;
    endcase
  end
  always @(negedge sck) if (fr && csn === 1'b0 && !hold && ph == P_OUT) begin
    if (obit == 0) next_byte;
    case (dw)
      1: begin dout[1] <= osr[7 - obit]; doe <= 4'b0010; end
      2: begin dout[1] <= osr[7 - obit]; dout[0] <= osr[6 - obit]; doe <= 4'b0011; end
      default: begin dout <= (obit == 0) ? osr[7:4] : osr[3:0]; doe <= 4'b1111; end
    endcase
    obit = obit + dw; if (obit >= 8) obit = 0;
  end
  // STARTUPE2's warnings (board runs: the model sets these flags)
  always @(posedge wfl[0]) begin ms = "GSR or GTS of STARTUPE2 is driven high: not modelled; tie them low (UG470)"; warn; end
  always @(posedge wfl[1]) begin ms = "a USRCCLKO edge while CS# is low before the switch: the first three USRCCLKO cycles after configuration do not reach the flash (UG470)"; warn; end
  always @(posedge wfl[2]) begin ms = "USRCCLKTS is 1 while CS# is low: CCLK is not driven, the flash gets no clock"; warn; end
endmodule

// The flash for a student's own testbench (plain Run Simulation, report 67 section 3.7): wire `sck` to the signal the design gives
// STARTUPE2.USRCCLKO. The three USRCCLKO cycles that STARTUPE2 swallows after configuration are not modelled here. CHIP 0 S25FL128S,
// 1 S25FL127S; TIMING 0 scaled (datasheet typical / 100), 1 datasheet; IMAGE: a binary file of up to 16 MiB ("" blank); the journal goes to
// JNL, the log to LOG.
module similera_qspi_flash #(parameter integer CHIP = 0, parameter integer TIMING = 0, parameter IMAGE = "", parameter JNL = "qspi.jnl",
    parameter LOG = "qspi.log", parameter [7:0] SR1 = 8'h00, parameter [7:0] CR1 = 8'h00)
  (input wire sck, input wire csn, inout wire dq0, inout wire dq1, inout wire dq2, inout wire dq3);
  wire [3:0] q, oe;
  pullup (dq0);
  pullup (dq1);
  pullup (dq2);
  pullup (dq3);
  similera_qspi_flash_core #(.JNL(JNL), .LOG(LOG), .IMAGE(IMAGE), .CHIP(CHIP), .TIMING(TIMING), .SR1_0(SR1), .CR1_0(CR1), .PLUS(0)) core (
    .sck(sck), .csn(csn), .din({dq3, dq2, dq1, dq0}), .wfl(3'b000), .dout(q), .doe(oe));
  assign dq0 = oe[0] ? q[0] : 1'bz;
  assign dq1 = oe[1] ? q[1] : 1'bz;
  assign dq2 = oe[2] ? q[2] : 1'bz;
  assign dq3 = oe[3] ? q[3] : 1'bz;
endmodule
