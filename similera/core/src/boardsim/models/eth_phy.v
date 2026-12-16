// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The Nexys A7's Ethernet PHY (report 68): an SMSC LAN8720A in RMII mode with REF_CLK in (MODE = 111, PHYAD = 1), after the datasheet Rev. 1.4
// (08-23-12) and, for the RMII framing, TI AN-1405 (SNLA076A); section and table numbers in report 68 section 2. No delays: everything runs on
// the rising edges of ETH_REFCLK and MDC (one block; the falling edges only time the clocks), so the same text runs in Icarus, Verilator's
// timing testbench and the fast path. Outputs change at the rising edge through non-blocking assignments. Timers are end times compared with
// the simulation time on every edge.
// TXD/TXEN are taken as they were before the time step of the REF_CLK edge (a change in the same step does not count, whatever the order of
// events), so every path reads the same bytes; such a change is noted once.
// Settings: parameters, or (PLUS = 1, board runs) plusargs: +similera_eth_timing=<0 scaled, 1 realistic>, +similera_eth_partner=<0 100fd,
// 1 100hd, 2 10fd, 3 10hd>, +similera_eth_pcmac=<12 hex>, +similera_eth_pcip=<8 hex>, +similera_eth_replies=<0|1>. Run-time values: `cable`
// (1 in) and `rxn` (the number of frames of the RX file that are due). The RX file (written by SIMILERA, records 'R' flags errpos(2) len(2)
// bytes, little-endian) is opened, read at the next record and closed for each frame, so records appended during a live run are read. Frames go
// to the journal JNL ('F' t_start(8) t_end(8) dir flags(2) len(2) bytes), events to the log LOG (time in ps, a tab, the event). Every $fseek
// result is used (Verilator 5.053 drops a $fseek whose result is not read).
// The virtual PC (report 68 section 3.6) is the block of tasks marked `the virtual PC` in this module: frames pass between it and the PHY in
// this module's memories, not through hierarchical names across modules.
module similera_eth_phy_core #(parameter RX = "board_eth_rx.bin", parameter JNL = "board_eth.frames", parameter LOG = "board_eth.log", parameter integer PLUS = 1, parameter integer TIMING = 0, parameter integer PARTNER = 0, parameter [47:0] PC_MAC = 48'h020000000001, parameter [31:0] PC_IP = 32'hC0A80101, parameter integer REPLIES = 1, parameter integer RSTB = 0, parameter integer CABLE0 = 1, parameter integer RXN0 = 0)
  (input wire refclk, input wire txen, input wire [1:0] txd, input wire rstn, input wire mdc, input wire mdio_i, input wire [3:0] straps, output reg drv, output reg crsdv, output reg [1:0] rxd, output reg rxer, output reg mdo, output reg mdoe, output reg intl);
  integer cable = CABLE0, rxn = RXN0;
  localparam integer LOGMAX = 20000;
  localparam [63:0] JMAX = 64'd268435456;
  localparam integer QS = 8, FMAX = 1536;
  // settings
  integer timing = TIMING, partner = PARTNER, replies = REPLIES;
  reg [63:0] v64;
  reg [47:0] pcmac;
  reg [31:0] pcip;
  reg [63:0] tlink, tsoft, tenergy;
  reg [3:0] padv;
  reg [15:0] pval;
  // files, log
  integer lf = 0, jf = 0, nl = 0, i, k, c;
  reg [63:0] jsize = 64'd0, now = 64'd0;
  reg jfull = 1'b0;
  reg [8*160-1:0] eb, eb2, ms;
  integer fcnt = 0;
  reg [4:0] fphy = 5'd0, freg = 5'd0;
  reg [15:0] fval = 16'd0;
  reg [63:0] ft = 64'd0;
  reg [31:0] w1 = 32'd0, wro = 32'd0, wun = 32'd0, wad = 32'd0;
  reg [7:0] wpc = 8'd0;
  // registers (report 68 section 3.3)
  reg [15:0] r0, r2, r3, r4, r5, r6, r26, r29, r30;
  reg [2:0] mode = 3'b111, spd = 3'b000;
  reg [4:0] phyad = 5'd1;
  reg r17_13 = 1'b0, r17_9 = 1'b0, r17_6 = 1'b0, r27_15 = 1'b0, r27_13 = 1'b0, r27_11 = 1'b0;
  reg [6:0] r31m = 7'b0000010;
  // state
  reg in_reset = 1'b0, hw_seen = 1'b0, link = 1'b0, lfell = 1'b0, an_done = 1'b0, energy = 1'b1, lsp = 1'b1, lfd = 1'b1;
  reg sr_busy = 1'b0, lk_on = 1'b0, intl_s = 1'b0, lb_s = 1'b0, iso_s = 1'b0, pd_s = 1'b0;
  reg [63:0] sr_end = 64'd0, lk_end = 64'd0, en_end = 64'd0, t_rlow = 64'd0, t_rhigh = 64'd0;
  // SMI frames that start less than this after ETH_RSTN rises are ignored (author 2026-12-09: on the board the first read at the reset's
  // release got no answer and the next one, 25.6 us later, did; the datasheet gives no time; 16 us is inside the measured window [I])
  localparam [63:0] TSMI = 64'd16000000;
  integer cab_l = -1;
  // clocks: falling edges counted by their own blocks
  integer rf_n = 1, rf_seen = 0, mf_n = 1, mf_seen = 0, rc_n = 0, m_n = 0;
  reg [63:0] rf_t = 64'd0, mf_t = 64'd0, rc_t0 = 64'd0, r_prev = 64'd0, m_prev = 64'd0;
  reg rr, mr;
  // TX sampling: the value before the time step of the edge
  reg [2:0] cur_v = 3'b000, old_v = 3'b000, nv, sv;
  reg [63:0] t_v = 64'hFFFFFFFFFFFFFFFF, t_ref = 64'hFFFFFFFFFFFFFFFF, tn;
  reg sameb = 1'b0;
  // `cable` and `rxn` as before the time step (a change at the time of an edge is seen at the next edge, whichever runs first)
  integer cab_c = CABLE0, cab_o = CABLE0, cab_x = CABLE0, rxn_c = RXN0, rxn_o = RXN0, rxn_x = RXN0;
  reg [63:0] t_c = 64'hFFFFFFFFFFFFFFFF, tc;
  // TX
  reg txa = 1'b0, tx100 = 1'b1, tsfd = 1'b0, t01 = 1'b0, tcol = 1'b0;
  integer tsub = 0, tn_b = 0, tbp = 0, gap_tx = 4095, gap_rx = 4095;
  reg [1:0] tdib = 2'b00;
  reg [7:0] tcur = 8'h00;
  reg [15:0] tfl = 16'd0;
  reg [63:0] tt0 = 64'd0;
  reg [7:0] tb [0:FMAX-1];
  // RX
  reg rxa = 1'b0, rx100 = 1'b1, rx_eof = 1'b0, fdue_seen = 1'b0, rok;
  integer rk = 0, rsub = 0, rtot = 0, rlen = 0, rerr = -1, rdir = 1, fidx = 0, eof_at = 0;
  reg [15:0] rfl = 16'd0;
  reg [63:0] rt0 = 64'd0, fdue_t = 64'd0;
  reg [31:0] foff = 32'd0;
  reg [7:0] rb [0:FMAX-1];
  // the queue of the virtual PC's replies and of loopback frames
  reg [7:0] qm [0:QS*FMAX-1];
  integer qlen [0:QS-1];
  reg [7:0] qdir [0:QS-1];
  reg [15:0] qfl [0:QS-1];
  reg [63:0] qt [0:QS-1];
  integer qh = 0, qn = 0;
  reg [7:0] pb [0:FMAX-1];
  // SMI
  integer ss = 0, sc = 0, ones = 0;
  reg [12:0] sh = 13'd0;
  reg [15:0] rv = 16'd0, wv = 16'd0;
  reg [4:0] pa = 5'd0, ra = 5'd0;
  reg [1:0] op = 2'b00;
  reg mdo_s = 1'b0, mdoe_s = 1'b0, bitv;

  // the lines are not driven before the first REF_CLK edge (the straps read 1 through their pull-ups)
  initial begin drv = 1'b0; crsdv = 1'b0; rxd = 2'b00; rxer = 1'b0; mdo = 1'b0; mdoe = 1'b0; intl = 1'b0; end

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
        $fwrite(lf, "%0d\tsmi rd %02hh %02hh %04hh", ft, fphy, freg, fval);
        if (fcnt > 1) $fwrite(lf, " x%0d", fcnt);
        $fwrite(lf, "\n"); $fflush(lf); nl = nl + 1; room;
      end
      fcnt = 0;
    end
  endtask
  // The message tasks take their text in `ms`, set by the caller just before the call (`begin ms = "..."; ev; end`), not as a task input:
  // the simulator inlines tasks and zeroes each inlined wide input on every entry of the calling block, used or not (Verilator: 217 x 1280
  // bits on every REF_CLK edge; report 69 section 8).
  task ev_at(input [63:0] t);
    begin
      if (lf != 0 && nl < LOGMAX) begin fold_flush; $fwrite(lf, "%0d\t%0s\n", t, ms); $fflush(lf); nl = nl + 1; room; end
    end
  endtask
  task ev;
    begin ev_at(tps(0)); end
  endtask
  task warn;
    begin
      $display("SIMILERA eth: %0s (at %0d ps)", ms, tps(0));
      $sformat(eb2, "warn %0s", ms); ms = eb2; ev;
    end
  endtask
  task warn1(input integer n);
    begin if (!w1[n]) begin w1[n] = 1'b1; warn; end end
  endtask
  task note1(input integer n);
    begin
      if (!w1[n]) begin
        w1[n] = 1'b1;
        $display("SIMILERA eth note: %0s (at %0d ps)", ms, tps(0));
        $sformat(eb2, "note %0s", ms); ms = eb2; ev;
      end
    end
  endtask
  function [8*5-1:0] mname(input s100, input sfd);
    mname = s100 ? (sfd ? "100fd" : "100hd") : (sfd ? "10fd" : "10hd");
  endfunction

  // ---------------------------------------------------------------- the journal
  task jt(input [63:0] t);
    begin $fwrite(jf, "%c%c%c%c%c%c%c%c", t[7:0], t[15:8], t[23:16], t[31:24], t[39:32], t[47:40], t[55:48], t[63:56]); end
  endtask
  // a frame: from the TX buffer (src 0) or the RX buffer (src 1)
  task jrec(input [63:0] t0, input [63:0] t1, input [7:0] dir, input [15:0] fl, input integer src, input integer n);
    reg [15:0] n16;
    begin
      n16 = n;
      if (jf != 0 && !jfull) begin
        if (jsize + 22 + n > JMAX) begin jfull = 1'b1; begin ms = "journal full"; ev; end end
        else begin
          if ($fseek(jf, 0, 2) != 0) begin ms = "a seek in the frame journal failed"; warn1(30); end
          $fwrite(jf, "F"); jt(t0); jt(t1); $fwrite(jf, "%c%c%c%c%c", dir, fl[7:0], fl[15:8], n16[7:0], n16[15:8]);
          for (i = 0; i < n; i = i + 1) $fwrite(jf, "%c", (src != 0) ? rb[i] : tb[i]);
          $fflush(jf);
          jsize = jsize + 22 + n;
        end
      end
    end
  endtask

  // ---------------------------------------------------------------- start
  initial begin
    v64 = {16'd0, PC_MAC}; pcmac = PC_MAC; pcip = PC_IP;
    if (PLUS != 0) begin
      if (!$value$plusargs("similera_eth_timing=%d", timing)) timing = TIMING;
      if (!$value$plusargs("similera_eth_partner=%d", partner)) partner = PARTNER;
      if ($value$plusargs("similera_eth_pcmac=%h", v64)) pcmac = v64[47:0];
      if ($value$plusargs("similera_eth_pcip=%h", v64)) pcip = v64[31:0];
      if (!$value$plusargs("similera_eth_replies=%d", replies)) replies = REPLIES;
    end
    if (timing != 0) begin tlink = 64'd1500000000000; tsoft = 64'd500000000000; tenergy = 64'd256000000000; end
    else begin tlink = 64'd20000000; tsoft = 64'd5000000; tenergy = 64'd25600000; end
    case (partner)
      1: begin padv = 4'b0111; pval = 16'h40E1; end
      2: begin padv = 4'b0011; pval = 16'h4061; end
      3: begin padv = 4'b0001; pval = 16'h4021; end
      default: begin padv = 4'b1111; pval = 16'h41E1; end
    endcase
    for (k = 0; k < QS; k = k + 1) begin qlen[k] = 0; qdir[k] = 8'd1; qfl[k] = 16'd0; qt[k] = 64'd0; end
    regs_reset(1'b1);
    jf = $fopen(JNL, "wb");
    lf = $fopen(LOG, "w");
    if (jf == 0) $display("SIMILERA eth: cannot write the frame journal %0s", JNL);
    if (lf != 0) begin
      $fwrite(lf, "0\tinit timing %0s partner %0s pc %02h:%02h:%02h:%02h:%02h:%02h %0d.%0d.%0d.%0d replies %0s\n", (timing != 0) ? "realistic" : "scaled",
              (partner == 1) ? "100hd" : (partner == 2) ? "10fd" : (partner == 3) ? "10hd" : "100fd",
              pcmac[47:40], pcmac[39:32], pcmac[31:24], pcmac[23:16], pcmac[15:8], pcmac[7:0], pcip[31:24], pcip[23:16], pcip[15:8], pcip[7:0], (replies != 0) ? "on" : "off");
      $fflush(lf); nl = nl + 1;
    end
    // power-on: straps latched, ENERGYON 1 (it falls after the energy time with no cable), the link timer from time 0; the cable's state is
    // taken at the first clock edge (a run-time input may not be set yet when this block runs)
    energy = 1'b1;
    lk_on = 1'b1; lk_end = tlink; en_end = tenergy;
  end
  final begin
    if (fcnt > 0 && lf != 0 && nl < LOGMAX) begin
      $fwrite(lf, "%0d\tsmi rd %02hh %02hh %04hh", ft, fphy, freg, fval);
      if (fcnt > 1) $fwrite(lf, " x%0d", fcnt);
      $fwrite(lf, "\n"); $fflush(lf);
    end
    if (txa && lf != 0) begin $fwrite(lf, "%0d\tunfinished tx\n", tps(0)); $fflush(lf); end
    if (rxa && lf != 0) begin $fwrite(lf, "%0d\tunfinished rx\n", tps(0)); $fflush(lf); end
  end

  // ---------------------------------------------------------------- registers
  // the register values a MODE gives (Table 3.4; MODE 111: register 0 is 3100h [I])
  task mode_regs(input [2:0] md);
    begin
      r4 = 16'h01E1;
      case (md)
        3'b000: r0 = 16'h0000;
        3'b001: r0 = 16'h0100;
        3'b010: r0 = 16'h2000;
        3'b011: r0 = 16'h2100;
        3'b100, 3'b101: begin r0 = 16'h3000; r4 = 16'h0081; end
        3'b110: r0 = 16'h3900;
        default: r0 = 16'h3100;
      endcase
    end
  endtask
  // every bit that is not NASR to its reset value; `hw`: a hardware reset (the NASR bits and ENERGYON too)
  task regs_reset(input hw);
    begin
      if (hw) begin mode = 3'b111; phyad = 5'd1; r27_11 = 1'b0; energy = 1'b1; end
      mode_regs(mode);
      r2 = 16'h0007; r3 = 16'hC0F1; r5 = 16'h0000; r6 = 16'h0000; r26 = 16'h0000; r29 = 16'h0000; r30 = 16'h0000;
      r17_13 = 1'b0; r17_9 = 1'b0; r17_6 = 1'b0; r27_15 = 1'b0; r27_13 = 1'b0; r31m = 7'b0000010; spd = 3'b000;
      link = 1'b0; lfell = 1'b0; an_done = 1'b0; lk_on = 1'b0;
      lb_s = r0[14]; iso_s = r0[10]; pd_s = r0[11];
    end
  endtask
  task upd_int;
    reg v;
    begin
      v = |(r29[7:1] & r30[7:1]);
      if (in_reset) v = 1'b0;
      if (v != intl_s) begin intl_s = v; intl <= v; $sformat(eb, "nint %0d", !v); begin ms = eb; ev; end end
    end
  endtask
  task irq(input integer b);
    begin r29[b] = 1'b1; upd_int; end
  endtask
  task link_down(input [63:0] t);
    begin
      if (link) begin link = 1'b0; lfell = 1'b1; begin ms = "link down"; ev_at(t); end irq(4); end
      if (an_done) begin an_done = 1'b0; if (!r17_6) begin r29[6] = 1'b0; upd_int; end end
    end
  endtask
  // the link timer from `t` (after a reset, a soft reset, a restart of auto-negotiation, a new forced mode, the cable put in, power up)
  task start_link(input [63:0] t);
    begin
      link_down(t);
      lk_on = 1'b0;
      if (cab_x != 0 && !r0[11] && !in_reset && !sr_busy) begin lk_on = 1'b1; lk_end = t + tlink; end
    end
  endtask
  task link_up(input [63:0] t, input an);
    begin
      link = 1'b1; spd = {lfd, lsp, !lsp};
      $sformat(eb, "link up %0s", mname(lsp, lfd)); begin ms = eb; ev_at(t); end
      if (an) begin an_done = 1'b1; r5 = pval; r6 = 16'h0003; irq(6); irq(1); end
    end
  endtask
  task link_resolve(input [63:0] t);
    reg [3:0] cm;
    begin
      if (r0[12]) begin
        cm = r4[8:5] & padv;
        if (cm == 4'd0) begin ms = "no link: no common mode"; ev_at(t); end
        else begin
          if (cm[3]) begin lsp = 1'b1; lfd = 1'b1; end else if (cm[2]) begin lsp = 1'b1; lfd = 1'b0; end
          else if (cm[1]) begin lsp = 1'b0; lfd = 1'b1; end else begin lsp = 1'b0; lfd = 1'b0; end
          link_up(t, 1'b1);
        end
      end else if (r0[13] ? (padv[3] | padv[2]) : (padv[1] | padv[0])) begin
        lsp = r0[13]; lfd = r0[8];
        link_up(t, 1'b0);
        if (lfd) begin ms = "duplex mismatch: forced full duplex, the partner takes half duplex"; warn1(9); end
      end else begin ms = r0[13] ? "no link: the partner has no 100 Mb/s mode" : "no link: the partner has no 10 Mb/s mode"; ev_at(t); end
    end
  endtask
  // timers whose end has passed
  task settle;
    begin
      if (sr_busy && now >= sr_end) begin sr_busy = 1'b0; begin ms = "soft reset done"; ev_at(sr_end); end start_link(sr_end); end
      if (lk_on && now >= lk_end) begin lk_on = 1'b0; link_resolve(lk_end); end
      if (cab_l == 0 && energy && now >= en_end) begin energy = 1'b0; begin ms = "energy off"; ev_at(en_end); end if (!r17_6) begin r29[7] = 1'b0; upd_int; end end
    end
  endtask
  // speed and duplex of the RMII now: the link's, or in loopback the link's or register 0's (full duplex) [I]
  function cur100(input dummy);
    cur100 = r0[14] ? (link ? lsp : r0[13]) : lsp;
  endfunction
  function curfd(input dummy);
    curfd = r0[14] ? 1'b1 : lfd;
  endfunction

  task rdreg(input [4:0] a, output [15:0] v);
    begin
      case (a)
        5'd0: v = {sr_busy, r0[14:9], r0[8], 8'h00};
        5'd1: begin v = 16'h7809 | (an_done ? 16'h0020 : 16'h0000) | ((link && !lfell) ? 16'h0004 : 16'h0000); lfell = 1'b0; if (!r17_6) begin r29[4] = 1'b0; upd_int; end end
        5'd2: v = r2;
        5'd3: v = r3;
        5'd4: v = r4;
        5'd5: v = r5;
        5'd6: begin v = r6; r6[1] = 1'b0; if (!r17_6) begin r29[1] = 1'b0; upd_int; end end
        5'd17: v = {2'b00, r17_13, 3'b000, r17_9, 2'b00, r17_6, 4'b0000, energy, 1'b0};
        5'd18: v = {8'h40, mode, phyad};
        5'd26: v = r26;
        5'd27: v = {r27_15, 1'b0, r27_13, 1'b0, r27_11, 11'd0};
        5'd29: begin v = r29 & 16'h00FE; if (!r17_6) begin r29 = 16'h0000; upd_int; end end
        5'd30: v = r30 & 16'h00FE;
        5'd31: v = {3'b000, an_done, r31m, spd, 2'b00};
        default: v = 16'hFFFF;
      endcase
    end
  endtask
  task wrreg(input [4:0] a, input [15:0] d);
    reg [15:0] cur, msk;
    reg rst;
    begin
      rdreg_q(a, cur);
      case (a)
        5'd0: msk = 16'hFF00; 5'd2, 5'd3: msk = 16'hFFFF; 5'd4: msk = 16'h2DFF; 5'd17: msk = 16'h2240; 5'd18: msk = 16'h40FF;
        5'd27: msk = 16'hA800; 5'd29: msk = r17_6 ? 16'h00FE : 16'h0000; 5'd30: msk = 16'h00FE; 5'd31: msk = 16'h0FE0;
        default: msk = 16'h0000;
      endcase
      if (a != 5'd0 && a != 5'd1 && a != 5'd2 && a != 5'd3 && a != 5'd4 && a != 5'd5 && a != 5'd6 && a != 5'd17 && a != 5'd18 && a != 5'd26 && a != 5'd27 && a != 5'd29 && a != 5'd30 && a != 5'd31) begin
        if (!wun[a]) begin wun[a] = 1'b1; $sformat(eb, "write to unsupported register %0d", a); begin ms = eb; warn; end end
      end else if (((d ^ cur) & ~msk) != 16'd0 && !(a == 5'd29 && r17_6)) begin
        if (!wro[a]) begin wro[a] = 1'b1; $sformat(eb, "write to register %0d: read-only bits ignored", a); begin ms = eb; warn; end end
      end
      case (a)
        5'd0: begin
          if (d[15]) begin
            begin ms = "soft reset"; ev; end
            link_down(now);
            sr_busy = 1'b1; sr_end = now + tsoft;
            regs_reset(1'b0);
            upd_int;
          end else begin
            rst = (d[12] != r0[12]) || (!d[12] && (d[13] != r0[13] || d[8] != r0[8])) || (d[9] && d[12]) || (r0[11] && !d[11]);
            if (d[14] != r0[14]) begin ms = d[14] ? "loopback on" : "loopback off"; ev; end
            if (d[10] != r0[10]) begin ms = d[10] ? "isolate on" : "isolate off"; ev; end
            if (d[11] && !r0[11]) begin begin ms = "power down"; ev; end link_down(now); lk_on = 1'b0; end
            if (!d[11] && r0[11]) begin ms = "power up"; ev; end
            if ((d[9] && d[12]) || (d[12] && !r0[12])) begin ms = "an restart"; ev; end
            r0 = {1'b0, d[14:10], 1'b0, d[8], 8'h00};
            lb_s = r0[14]; iso_s = r0[10]; pd_s = r0[11];
            if (rst && !r0[11]) start_link(now);
          end
        end
        5'd2: r2 = d;
        5'd3: r3 = d;
        5'd4: r4 = (r4 & ~msk) | (d & msk);
        5'd17: begin
          r17_13 = d[13]; r17_9 = d[9]; r17_6 = d[6];
          if (d[13]) begin ms = "energy detect power-down (17.13) is not modelled"; warn1(15); end
          if (d[9]) begin ms = "far loopback (17.9) is not modelled"; warn1(14); end
        end
        5'd18: begin mode = d[7:5]; phyad = d[4:0]; end
        5'd27: begin r27_15 = d[15]; r27_13 = d[13]; r27_11 = d[11]; end
        5'd29: if (r17_6) begin
          // alternate mode: a flag written 1 clears once its condition is gone (Table 3.3)
          if (d[7] && !energy) r29[7] = 1'b0;
          if (d[6] && !an_done) r29[6] = 1'b0;
          if (d[4] && link) r29[4] = 1'b0;
          if (d[1] && !r6[1]) r29[1] = 1'b0;
          r29[5] = r29[5] & ~d[5]; r29[3] = r29[3] & ~d[3]; r29[2] = r29[2] & ~d[2];
          upd_int;
        end
        5'd30: begin r30 = d & 16'h00FE; upd_int; end
        5'd31: r31m = d[11:5];
        default: ;
      endcase
    end
  endtask
  // a register's value without the side effects of a read (for the read-only check of a write)
  task rdreg_q(input [4:0] a, output [15:0] v);
    begin
      case (a)
        5'd0: v = {sr_busy, r0[14:9], r0[8], 8'h00};
        5'd1: v = 16'h7809 | (an_done ? 16'h0020 : 16'h0000) | ((link && !lfell) ? 16'h0004 : 16'h0000);
        5'd2: v = r2; 5'd3: v = r3; 5'd4: v = r4; 5'd5: v = r5; 5'd6: v = r6;
        5'd17: v = {2'b00, r17_13, 3'b000, r17_9, 2'b00, r17_6, 4'b0000, energy, 1'b0};
        5'd18: v = {8'h40, mode, phyad};
        5'd26: v = r26;
        5'd27: v = {r27_15, 1'b0, r27_13, 1'b0, r27_11, 11'd0};
        5'd29: v = r29 & 16'h00FE; 5'd30: v = r30 & 16'h00FE;
        5'd31: v = {3'b000, an_done, r31m, spd, 2'b00};
        default: v = 16'hFFFF;
      endcase
    end
  endtask

  // ---------------------------------------------------------------- the virtual PC (report 68 section 3.6)
  function [31:0] crc_upd(input [31:0] c0, input [7:0] b);
    integer j;
    reg [31:0] x;
    begin
      x = c0 ^ {24'd0, b};
      for (j = 0; j < 8; j = j + 1) x = x[0] ? ((x >> 1) ^ 32'hEDB88320) : (x >> 1);
      crc_upd = x;
    end
  endfunction
  // the ones' complement checksum of pb[st .. st+len-1], starting from `init`
  function [15:0] csum(input integer st, input integer len, input [31:0] init);
    integer j;
    reg [31:0] s;
    begin
      s = init;
      for (j = 0; j < len; j = j + 2) s = s + {pb[st + j], ((j + 1 < len) ? pb[st + j + 1] : 8'h00)};
      s = {16'd0, s[15:0]} + {16'd0, s[31:16]};
      s = {16'd0, s[15:0]} + {16'd0, s[31:16]};
      s = {16'd0, s[15:0]} + {16'd0, s[31:16]};
      csum = ~s[15:0];
    end
  endfunction
  task pcnote(input integer n);
    begin if (!wpc[n]) begin wpc[n] = 1'b1; $sformat(eb2, "note the PC does not answer %0s", ms); ms = eb2; ev; end end
  endtask
  // pb[0 .. len-1] padded to 60 bytes, with its FCS; returns the length
  task fcs_pad(inout integer len);
    reg [31:0] cr;
    begin
      while (len < 60) begin pb[len] = 8'h00; len = len + 1; end
      cr = 32'hFFFFFFFF;
      for (i = 0; i < len; i = i + 1) cr = crc_upd(cr, pb[i]);
      cr = ~cr;
      pb[len] = cr[7:0]; pb[len + 1] = cr[15:8]; pb[len + 2] = cr[23:16]; pb[len + 3] = cr[31:24];
      len = len + 4;
    end
  endtask
  // pb[0 .. len-1] into the queue, due now
  task enq(input integer len, input [7:0] dir, input [15:0] fl);
    integer s;
    begin
      if (qn >= QS) begin ms = "drop rx: the queue of replies is full"; ev; end
      else begin
        s = (qh + qn) % QS;
        for (i = 0; i < len; i = i + 1) qm[s * FMAX + i] = pb[i];
        qlen[s] = len; qdir[s] = dir; qfl[s] = fl; qt[s] = now; qn = qn + 1;
      end
    end
  endtask
  // a frame the board sent (tb[0 .. n-1], FCS included)
  task vpc(input integer n);
    reg [31:0] cr;
    reg [15:0] et, tot, ul, cs;
    reg ok;
    integer len;
    begin
      for (i = 0; i < n; i = i + 1) pb[i] = tb[i];
      cr = 32'hFFFFFFFF;
      if (n >= 18) for (i = 0; i < n - 4; i = i + 1) cr = crc_upd(cr, tb[i]);
      cr = ~cr;
      if (n < 18) ;
      else if ({tb[n - 1], tb[n - 2], tb[n - 3], tb[n - 4]} != cr) begin ms = "a frame with a bad FCS"; pcnote(0); end
      else if (!({tb[0], tb[1], tb[2], tb[3], tb[4], tb[5]} == pcmac || {tb[0], tb[1], tb[2], tb[3], tb[4], tb[5]} == 48'hFFFFFFFFFFFF)) ;
      else if (n > 1518) begin ms = "a frame over 1,518 bytes"; pcnote(1); end
      else begin
        et = {tb[12], tb[13]};
        if (et == 16'h8100) begin ms = "a frame with a VLAN tag"; pcnote(2); end
        else if (et == 16'h0806) begin
          if (n - 4 >= 42 && {tb[14], tb[15]} == 16'h0001 && {tb[16], tb[17]} == 16'h0800 && tb[18] == 8'd6 && tb[19] == 8'd4 && {tb[20], tb[21]} == 16'h0001
              && {tb[38], tb[39], tb[40], tb[41]} == pcip) begin
            for (i = 0; i < 6; i = i + 1) begin pb[i] = tb[22 + i]; pb[32 + i] = tb[22 + i]; end
            {pb[6], pb[7], pb[8], pb[9], pb[10], pb[11]} = pcmac;
            pb[20] = 8'h00; pb[21] = 8'h02;
            {pb[22], pb[23], pb[24], pb[25], pb[26], pb[27]} = pcmac;
            {pb[28], pb[29], pb[30], pb[31]} = pcip;
            for (i = 0; i < 4; i = i + 1) pb[38 + i] = tb[28 + i];
            len = 42; fcs_pad(len);
            begin ms = "reply arp"; ev; end enq(len, 8'd1, 16'h0010);
          end
        end else if (et == 16'h0800 && n - 4 >= 34) begin
          tot = {tb[16], tb[17]};
          if (tb[14][7:4] == 4'd4 && tb[14][3:0] != 4'd5) begin ms = "an IP packet with options"; pcnote(3); end
          else if (tb[14] != 8'h45) ;
          else if (({tb[20], tb[21]} & 16'h3FFF) != 16'd0) begin ms = "an IP fragment"; pcnote(4); end
          else if (csum(14, 20, 32'd0) != 16'd0) begin ms = "an IP packet with a bad header checksum"; pcnote(5); end
          else if (tot < 20 || 14 + tot > n - 4) begin ms = "an IP packet with a bad total length"; pcnote(6); end
          else if ({tb[30], tb[31], tb[32], tb[33]} != pcip) ;
          else begin
            ok = 1'b0;
            if (tb[23] == 8'd1 && tot >= 28 && tb[34] == 8'd8) begin
              pb[34] = 8'd0; pb[35] = 8'd0; pb[36] = 8'd0; pb[37] = 8'd0;
              cs = csum(34, tot - 20, 32'd0); pb[36] = cs[15:8]; pb[37] = cs[7:0];
              ok = 1'b1; begin ms = "reply icmp"; ev; end
            end else if (tb[23] == 8'd17 && tot >= 28 && {tb[36], tb[37]} == 16'd7) begin
              ul = {tb[38], tb[39]};
              if (ul < 8 || ul > tot - 20) begin ms = "a UDP datagram with a bad length"; pcnote(7); end
              else begin
                pb[34] = tb[36]; pb[35] = tb[37]; pb[36] = tb[34]; pb[37] = tb[35]; pb[40] = 8'd0; pb[41] = 8'd0;
                // the pseudo-header: source (the PC), destination (the board), protocol 17, UDP length
                cs = csum(34, ul, {16'd0, pcip[31:16]} + {16'd0, pcip[15:0]} + {16'd0, tb[26], tb[27]} + {16'd0, tb[28], tb[29]} + 32'd17 + {16'd0, ul});
                if (cs == 16'd0) cs = 16'hFFFF;
                pb[40] = cs[15:8]; pb[41] = cs[7:0];
                ok = 1'b1; begin ms = "reply udp"; ev; end
              end
            end
            if (ok) begin
              for (i = 0; i < 6; i = i + 1) pb[i] = tb[6 + i];
              {pb[6], pb[7], pb[8], pb[9], pb[10], pb[11]} = pcmac;
              pb[20] = 8'd0; pb[21] = 8'd0; pb[22] = 8'd64; pb[24] = 8'd0; pb[25] = 8'd0;
              {pb[26], pb[27], pb[28], pb[29]} = pcip;
              for (i = 0; i < 4; i = i + 1) pb[30 + i] = tb[26 + i];
              cs = csum(14, 20, 32'd0); pb[24] = cs[15:8]; pb[25] = cs[7:0];
              len = 14 + tot; fcs_pad(len);
              enq(len, 8'd1, 16'h0010);
            end
          end
        end
      end
    end
  endtask

  // ---------------------------------------------------------------- receive (report 68 section 3.5)
  // record `fidx` of the RX file into the RX buffer
  task rx_load(output ok);
    integer f, c0, fl, e0, e1, l0, l1, bad;
    begin
      ok = 1'b0; bad = 0; f = 0;
      if (RX != "") f = $fopen(RX, "rb");
      if (f != 0) begin
        if ($fseek(f, foff, 0) == 0) begin
          c0 = $fgetc(f);
          if (c0 == 82) begin
            fl = $fgetc(f); e0 = $fgetc(f); e1 = $fgetc(f); l0 = $fgetc(f); l1 = $fgetc(f);
            if (l1 >= 0) begin
              rlen = l0 + 256 * l1;
              if (rlen > FMAX) rlen = FMAX;
              for (k = 0; k < rlen; k = k + 1) begin c = $fgetc(f); if (c < 0) bad = 1; rb[k] = c[7:0]; end
              if (bad == 0) begin
                ok = 1'b1; rerr = (fl % 2 == 1) ? e0 + 256 * e1 : -1;
                foff = foff + 6 + l0 + 256 * l1;
              end
            end
          end
        end
        $fclose(f);
      end
    end
  endtask
  task rx_end_rec;
    begin
      jrec(rt0, now, rdir[7:0], rfl, 1, rlen);
      $sformat(eb, "rx %0d bytes", rlen); begin ms = eb; ev; end
      if (rerr >= 0 && rx100) r26 = r26 + 16'd1;
    end
  endtask
  // one RMII di-bit of the frame being received (or the end)
  task rx_step;
    integer bi, j;
    reg [7:0] by;
    begin
      if (rk < 2) begin crsdv <= 1'b1; rxd <= 2'b00; rxer <= 1'b0; end
      else if (rk < 34) begin
        bi = (rk - 2) / 4; j = (rk - 2) % 4; by = (bi < 7) ? 8'h55 : 8'hD5;
        crsdv <= 1'b1; rxd <= {by[2 * j + 1], by[2 * j]}; rxer <= 1'b0;
      end else if (rk < rtot) begin
        bi = (rk - 34) / 4; j = (rk - 34) % 4; by = rb[bi];
        // the end of carrier comes before the data is out: CRS_DV low on the first di-bit of each nibble of the last byte, high on the
        // second (datasheet 3.4.1; author 2026-12-09: always; how many nibbles toggle on the silicon is not stated, one byte here [I])
        crsdv <= (bi == rlen - 1) ? (j % 2 == 1) : 1'b1;
        if (rerr >= 0 && bi >= rerr) begin rxd <= 2'b01; rxer <= 1'b1; end else begin rxd <= {by[2 * j + 1], by[2 * j]}; rxer <= 1'b0; end
      end else begin
        crsdv <= 1'b0; rxd <= 2'b00; rxer <= 1'b0; rxa = 1'b0; gap_rx = 0;
        rx_end_rec;
      end
      rk = rk + 1;
    end
  endtask
  // the next frame due: dropped, started, or left waiting for the line
  task rx_next;
    reg usefile, drop, fd;
    integer g;
    reg [8*40-1:0] why;
    begin
      if (rx_eof && rxn_x != eof_at && PLUS != 0) rx_eof = 1'b0;
      usefile = (rxn_x > fidx) && !rx_eof;
      if (usefile && !fdue_seen) begin fdue_seen = 1'b1; fdue_t = now; end
      if (usefile || qn > 0) begin
        usefile = usefile && (qn == 0 || fdue_t <= qt[qh]);
        why = "";
        if (pd_s) why = "powered down"; else if (iso_s) why = "isolated";
        else if (!usefile && qdir[qh] == 8'd2) begin if (!lb_s) why = "loopback off"; end
        else if (lb_s) why = "loopback (line disconnected)";
        else if (!link && PLUS != 0) why = "link down";
        else if (!link) why = "wait";
        drop = (why != "") && (why != "wait");
        fd = curfd(0);
        g = cur100(0) ? 48 : 480;
        if (drop || (why == "" && (fd || !txa) && gap_rx >= g && gap_tx >= g)) begin
          rok = 1'b1;
          if (usefile) begin
            rx_load(rok);
            if (!rok) begin rx_eof = 1'b1; eof_at = rxn_x; if (PLUS != 0) begin $sformat(eb, "the RX file could not be read at frame %0d", fidx + 1); begin ms = eb; warn1(16); end end end
            else begin fidx = fidx + 1; fdue_seen = 1'b0; rdir = 1; rfl = 16'd0; if (rerr >= 0) rfl = rfl | 16'h0008; end
          end else begin
            for (i = 0; i < qlen[qh]; i = i + 1) rb[i] = qm[qh * FMAX + i];
            rlen = qlen[qh]; rdir = qdir[qh]; rfl = qfl[qh]; rerr = -1;
            qh = (qh + 1) % QS; qn = qn - 1;
          end
          if (rok) begin
            if (drop) begin
              rfl = rfl | 16'h0040;
              jrec(now, now, rdir[7:0], rfl, 1, rlen);
              $sformat(eb, "drop rx: %0s", why); begin ms = eb; ev; end
            end else begin
              rxa = 1'b1; rk = 0; rsub = 0; rx100 = cur100(0); rt0 = now;
              if (!rx100) rfl = rfl | 16'h0080;
              rtot = 34 + 4 * rlen;
              rx_step;
              rsub = rx100 ? 0 : 1;
            end
          end
        end
      end
    end
  endtask

  // ---------------------------------------------------------------- transmit (report 68 section 3.5)
  task tx_dibit(input [1:0] d);
    begin
      if (!tsfd) begin
        if (d == 2'b01) t01 = 1'b1;
        else if (d == 2'b11 && t01) begin tsfd = 1'b1; tcur = 8'h00; tbp = 0; end
      end else begin
        tcur[2 * tbp] = d[0]; tcur[2 * tbp + 1] = d[1];
        tbp = tbp + 1;
        if (tbp == 4) begin
          if (tn_b < FMAX) tb[tn_b] = tcur; else tfl = tfl | 16'h0020;
          tn_b = tn_b + 1; tbp = 0; tcur = 8'h00;
        end
      end
    end
  endtask
  task tx_end;
    integer n;
    reg [7:0] dir;
    begin
      txa = 1'b0; gap_tx = 0;
      if (!tsfd) tfl = tfl | 16'h0001;
      if (tsfd && tbp != 0) tfl = tfl | 16'h0002;
      if (!tx100) tfl = tfl | 16'h0080;
      if (tcol) tfl = tfl | 16'h0100;
      n = (tn_b > FMAX) ? FMAX : tn_b;
      dir = 8'd0;
      if (pd_s) begin tfl = tfl | 16'h0040; begin ms = "tx while powered down"; warn1(11); end end
      else if (iso_s) begin tfl = tfl | 16'h0040; begin ms = "tx while isolated"; warn1(12); end end
      else if (lb_s) dir = 8'd2;
      else if (!link) begin tfl = tfl | 16'h0044; begin ms = "tx before link up"; warn1(10); end end
      jrec(tt0, now, dir, tfl, 0, n);
      if (tfl & 16'h0040) begin $sformat(eb, "drop tx: %0d bytes", n); begin ms = eb; ev; end end
      else begin
        $sformat(eb, "tx %0d bytes", n); begin ms = eb; ev; end
        if (dir == 8'd2) begin for (i = 0; i < n; i = i + 1) pb[i] = tb[i]; enq(n, 8'd2, 16'd0); end
        else if (replies != 0 && (tfl & 16'h0003) == 16'd0) vpc(n);
      end
      if (!rxa && !curfd(0)) crsdv <= 1'b0;
    end
  endtask

  // ---------------------------------------------------------------- the clocks
  always @(negedge refclk) begin rf_n = rf_n + 1; rf_t = tps(0); end
  always @(negedge mdc) begin mf_n = mf_n + 1; mf_t = tps(0); end
  // TXD/TXEN: the value before the time step, and a change in the step of a REF_CLK edge
  always @(txen or txd) begin
    nv = {txen === 1'b1, txd};
    if (nv !== cur_v) begin
      tn = tps(0);
      if (tn != t_v) begin old_v = cur_v; t_v = tn; end
      cur_v = nv;
      if (tn == t_ref) sameb = 1'b1;
    end
  end

  always @(cable or rxn) begin
    if (cable != cab_c || rxn != rxn_c) begin
      tc = tps(0);
      if (tc != t_c) begin cab_o = cab_c; rxn_o = rxn_c; t_c = tc; end
      cab_c = cable; rxn_c = rxn;
    end
  end

  // hardware reset (ETH_RSTN), seen at the clock edges
  task chk_reset;
    reg [63:0] d;
    begin
      if (!in_reset && rstn === 1'b0) begin
        in_reset = 1'b1; t_rlow = now; begin ms = "reset low"; ev; end
        txa = 1'b0; rxa = 1'b0; qn = 0; ss = 0; ones = 0; mdoe_s = 1'b0; sr_busy = 1'b0;
        regs_reset(1'b1);
        drv <= 1'b0; mdoe <= 1'b0; intl <= 1'b0; intl_s = 1'b0; crsdv <= 1'b0; rxd <= 2'b00; rxer <= 1'b0;
      end else if (in_reset && rstn === 1'b1) begin
        in_reset = 1'b0; hw_seen = 1'b1; t_rhigh = now;
        d = now - t_rlow;
        if (d < 64'd100000000) begin $sformat(eb, "ETH_RSTN low for %0d us (at least 100 us, Table 5.8)", d / 1000000); begin ms = eb; warn; end end
        if (straps !== 4'b1111) begin ms = "strap pins not high at reset release: on the board MODE/PHYAD would change; the model keeps MODE 111, PHYAD 1"; warn1(6); end
        begin ms = "reset high mode 111 phyad 1"; ev; end
        if (!energy) begin ms = "energy on"; ev; end energy = 1'b1; if (cab_l == 0) en_end = now + tenergy;
        drv <= 1'b1;
        start_link(now);
      end
    end
  endtask

  always @(posedge refclk or posedge mdc) begin
    now = tps(0);
    rr = (refclk === 1'b1) && (rf_n != rf_seen);
    if (rr) rf_seen = rf_n;
    mr = (mdc === 1'b1) && (mf_n != mf_seen);
    if (mr) mf_seen = mf_n;
    if (rr || mr) begin
      if (cable != cab_c || rxn != rxn_c) begin cab_x = cab_c; rxn_x = rxn_c; end
      else if (t_c == now) begin cab_x = cab_o; rxn_x = rxn_o; end
      else begin cab_x = cable; rxn_x = rxn; end
      if (cab_l < 0) begin cab_l = cab_x; if (cab_x == 0) lk_on = 1'b0; end
      chk_reset;
      settle;
      if (cab_x != cab_l) begin
        cab_l = cab_x;
        if (cab_x != 0) begin
          begin ms = "cable in"; ev; end
          if (!energy) begin energy = 1'b1; begin ms = "energy on"; ev; end irq(7); end
          if (!in_reset) start_link(now);
        end else begin
          begin ms = "cable out"; ev; end link_down(now); lk_on = 1'b0; en_end = now + tenergy;
        end
      end
    end
    // ---- REF_CLK
    if (rr) begin
      // its frequency and high time, once, after 64 edges
      rc_n = rc_n + 1;
      if (rc_n == 64) rc_t0 = now;
      if (rc_n == 80) begin
        if (now - rc_t0 < 64'd316800 || now - rc_t0 > 64'd323200) begin $sformat(eb, "REF_CLK is %0d.%02d MHz (50 MHz expected)", 1600000000 / (now - rc_t0) / 100, 1600000000 / (now - rc_t0) % 100); begin ms = eb; warn1(0); end end
        if (rf_t > r_prev && ((rf_t - r_prev) * 100 < (now - r_prev) * 35 || (rf_t - r_prev) * 100 > (now - r_prev) * 65)) begin
          $sformat(eb, "REF_CLK high time %0d %% (35-65 %% allowed)", (rf_t - r_prev) * 100 / (now - r_prev)); begin ms = eb; warn1(1); end
        end
      end
      r_prev = now;
      // TXD/TXEN before this time step
      if (t_v == now) sv = old_v; else sv = cur_v;
      if (sameb || t_v == now) begin sameb = 1'b0; begin ms = "TXD/TXEN change at the REF_CLK edge: the PHY takes the value from before the edge (hold 1.5 ns, Table 5.10)"; note1(13); end end
      t_ref = now;
      if (gap_tx < 4095 && !txa) gap_tx = gap_tx + 1;
      if (gap_rx < 4095 && !rxa) gap_rx = gap_rx + 1;
      if (!in_reset) begin
        if (iso_s) drv <= 1'b0; else drv <= 1'b1;
        // transmit
        if (!txa) begin
          if (sv[2]) begin
            if (RSTB != 0 && !hw_seen) begin ms = "no hardware reset before the first SMI frame or TXEN (one is required after power-up, 3.8.5.1)"; warn1(5); end
            txa = 1'b1; tt0 = now; tsub = 0; tx100 = cur100(0); tsfd = 1'b0; t01 = 1'b0; tn_b = 0; tbp = 0; tcur = 8'h00; tfl = 16'd0; tcol = 1'b0;
            if (rxa && !curfd(0)) begin tcol = 1'b1; rfl = rfl | 16'h0100; begin ms = "collision: not modelled; both frames delivered"; warn1(8); end end
          end
        end
        if (txa) begin
          if (!sv[2]) tx_end;
          else begin
            if (tx100 || tsub == 0) begin tx_dibit(sv[1:0]); tdib = sv[1:0]; end
            else if (sv[1:0] != tdib) begin ms = "TXD changed within a 10 Mb/s di-bit"; warn1(7); end
            if (!tx100) tsub = (tsub == 9) ? 0 : tsub + 1;
          end
        end
        // receive
        if (rxa) begin
          if (rx100 || rsub == 0) rx_step;
          if (!rx100 && rxa) rsub = (rsub == 9) ? 0 : rsub + 1;
        end else rx_next;
        // half duplex: carrier while the board transmits
        if (!rxa && !curfd(0) && !pd_s) begin if (txa) begin crsdv <= 1'b1; rxd <= 2'b00; end end
        if (pd_s && !rxa) begin crsdv <= 1'b0; rxd <= 2'b00; rxer <= 1'b0; end
      end
    end
    // ---- MDC: the SMI (3.5)
    if (mr) begin
      m_n = m_n + 1;
      if (m_n > 1) begin
        if (now - m_prev < 64'd400000) begin $sformat(eb, "MDC period %0d ns (at least 400 ns)", (now - m_prev) / 1000); begin ms = eb; warn1(2); end end
        if (mf_t > m_prev && (mf_t - m_prev < 64'd160000 || now - mf_t < 64'd160000)) begin
          $sformat(eb, "MDC high/low %0d/%0d ns (at least 160 ns)", (mf_t - m_prev) / 1000, (now - mf_t) / 1000); begin ms = eb; warn1(3); end
        end
      end
      m_prev = now;
      if (!in_reset) begin
        bitv = (mdio_i === 1'b0) ? 1'b0 : 1'b1;
        case (ss)
          0: begin
            if (bitv) begin if (ones < 32) ones = ones + 1; end
            else begin
              if (ones >= 32) begin
                if (hw_seen && now - t_rhigh < TSMI) begin
                  $sformat(eb, "SMI frame %0d.%0d us after ETH_RSTN rose ignored: the PHY answers from 16 us (on the board the first read failed)",
                           (now - t_rhigh) / 1000000, (now - t_rhigh) / 100000 % 10);
                  begin ms = eb; warn1(17); end
                end else begin ss = 1; sc = 1; sh = 13'd0; end
              end
              ones = 0;
            end
          end
          1: begin
            sh = {sh[11:0], bitv}; sc = sc + 1;
            if (sc == 14) begin
              op = sh[11:10]; pa = sh[9:5]; ra = sh[4:0];
              if (!sh[12] || (op != 2'b10 && op != 2'b01)) begin ss = 0; ones = 0; end
              else begin
                if (RSTB != 0 && !hw_seen) begin ms = "no hardware reset before the first SMI frame or TXEN (one is required after power-up, 3.8.5.1)"; warn1(5); end
                sc = 0;
                if (pa != phyad) begin
                  if (!wad[pa]) begin wad[pa] = 1'b1; $sformat(eb, "SMI frame to PHY address %0d ignored", pa); begin ms = eb; warn; end end
                  ss = 4;
                end else if (op == 2'b10) begin
                  rdreg(ra, rv);
                  if (fcnt > 0 && fphy == pa && freg == ra && fval == rv) fcnt = fcnt + 1;
                  else begin fold_flush; fcnt = 1; fphy = pa; freg = ra; fval = rv; ft = now; end
                  ss = 2;
                end else begin ss = 3; wv = 16'd0; end
              end
            end
          end
          2: begin
            sc = sc + 1;
            if (sc >= 2 && mdoe_s && mdio_i !== mdo_s) begin
              begin ms = "MDIO driven by the design while the PHY drives it"; warn1(4); end
            end
            if (sc == 1) begin mdo_s = 1'b0; mdoe_s = 1'b1; end
            else if (sc <= 17) mdo_s = rv[17 - sc];
            else begin mdoe_s = 1'b0; ss = 0; ones = 0; end
            mdo <= mdo_s; mdoe <= mdoe_s;
          end
          3: begin
            sc = sc + 1;
            if (sc > 2) begin
              wv = {wv[14:0], bitv};
              if (sc == 18) begin
                $sformat(eb, "smi wr %02hh %02hh %04hh", pa, ra, wv); begin ms = eb; ev; end
                wrreg(ra, wv); ss = 0; ones = 0;
              end
            end
          end
          default: begin sc = sc + 1; if (sc == 18) begin ss = 0; ones = 0; end end
        endcase
      end
    end
  end
endmodule

// The PHY for students' own testbenches (report 68 section 3.11): the lines as on the board (pulled up where the board's straps are); every
// frame of the RX file (written by `similera-cli eth-frames`) waits for the link and is received in order; no plusargs.
module similera_lan8720a #(parameter integer TIMING = 0, parameter integer PARTNER = 0, parameter [47:0] PC_MAC = 48'h020000000001, parameter [31:0] PC_IP = 32'hC0A80101,
    parameter integer REPLIES = 1, parameter RX = "", parameter JNL = "eth.frames", parameter LOG = "eth.log", parameter integer CABLE = 1)
  (input wire refclk, input wire txen, input wire [1:0] txd, output wire crsdv, output wire [1:0] rxd, output wire rxer, input wire rstn, input wire mdc, inout wire mdio, output wire intn);
  wire drv, c, e, mo, moe, il;
  wire [1:0] d;
  pullup (crsdv);
  pullup (rxd[0]);
  pullup (rxd[1]);
  pullup (rxer);
  pullup (mdio);
  pullup (intn);
  similera_eth_phy_core #(.RX(RX), .JNL(JNL), .LOG(LOG), .PLUS(0), .TIMING(TIMING), .PARTNER(PARTNER), .PC_MAC(PC_MAC), .PC_IP(PC_IP), .REPLIES(REPLIES), .RSTB(1), .CABLE0(CABLE), .RXN0(32'h7FFFFFFF))
    core (.refclk(refclk), .txen(txen), .txd(txd), .rstn(rstn), .mdc(mdc), .mdio_i(mdio), .straps({rxer, crsdv, rxd[1], rxd[0]}), .drv(drv), .crsdv(c), .rxd(d), .rxer(e), .mdo(mo), .mdoe(moe), .intl(il));
  assign crsdv = drv ? c : 1'bz;
  assign rxd[0] = drv ? d[0] : 1'bz;
  assign rxd[1] = drv ? d[1] : 1'bz;
  assign rxer = drv ? e : 1'bz;
  assign mdio = moe ? mo : 1'bz;
  assign intn = il ? 1'b0 : 1'bz;
endmodule
