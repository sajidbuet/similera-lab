// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Report 68 acceptance 2-7: a direct driver of `similera_eth_phy_core` (the PHY model). Parameters (set with iverilog -P): PARTNER (0 100fd,
// 1 100hd, 2 10fd, 3 10hd), SEQ (0 the whole sequence, 1 the link only), TIMING (1 realistic: REF_CLK is slowed to 1 MHz so that the
// 1.5 s link time takes 1.5 million edges; the REF_CLK warning is expected). Results are `CHECK <name> <hex>` lines; the log and the journal
// are read by core/tests/eth.rs. The RX file `rx.bin` (written by the test) holds: 1 an ARP request from the PC, 2 the same with a bad FCS,
// 3 the same with RXER from byte 20, 4 an ARP request (dropped: link down).
`timescale 1ns/1ps
module tb;
  parameter integer PARTNER = 0, SEQ = 0, TIMING = 0;
  localparam real HALF = TIMING ? 500.0 : 10.0;
  reg refclk = 1'b0, txen = 1'b0, rstn = 1'b0, mdc = 1'b0, mdo_m = 1'b1, mdoe_m = 1'b0, keep = 1'b0;
  reg [1:0] txd = 2'b00;
  wire drv, c, e, mo, moe, il, mdio;
  wire [1:0] d;
  pullup (mdio);
  assign mdio = moe ? mo : 1'bz;
  assign mdio = mdoe_m ? mdo_m : 1'bz;
  always #(HALF) refclk = ~refclk;
  similera_eth_phy_core #(.RX("rx.bin"), .JNL("tb.frames"), .LOG("tb.log"), .TIMING(TIMING), .PARTNER(PARTNER), .CABLE0(0)) phy
    (.refclk(refclk), .txen(txen), .txd(txd), .rstn(rstn), .mdc(mdc), .mdio_i(mdio), .straps(4'b1111), .drv(drv), .crsdv(c), .rxd(d),
     .rxer(e), .mdo(mo), .mdoe(moe), .intl(il));
  wire intn = !il;

  // ---- SMI master: MDC 2.5 MHz, MDIO sampled just before the rising edge
  task mclk; begin #200 mdc = 1'b1; #200 mdc = 1'b0; end endtask
  task rd(input [4:0] pa, input [4:0] r, output [15:0] v);
    integer i;
    reg [13:0] h;
    begin
      h = {2'b01, 2'b10, pa, r};
      mdoe_m = 1'b1;
      for (i = 0; i < 32; i = i + 1) begin mdo_m = 1'b1; mclk; end
      for (i = 13; i >= 0; i = i - 1) begin mdo_m = h[i]; mclk; end
      mdoe_m = keep;
      mclk; mclk;
      for (i = 15; i >= 0; i = i - 1) begin #199 v[i] = mdio; #1 mdc = 1'b1; #200 mdc = 1'b0; end
      mclk;
    end
  endtask
  task wr(input [4:0] pa, input [4:0] r, input [15:0] v);
    integer i;
    reg [31:0] f;
    begin
      f = {2'b01, 2'b01, pa, r, 2'b10, v};
      mdoe_m = 1'b1;
      for (i = 0; i < 32; i = i + 1) begin mdo_m = 1'b1; mclk; end
      for (i = 31; i >= 0; i = i - 1) begin mdo_m = f[i]; mclk; end
      mdoe_m = 1'b0; mclk;
    end
  endtask
  reg [15:0] v;
  reg [8*12-1:0] nm;
  task chk(input [8*12-1:0] n, input [4:0] r); begin rd(5'd1, r, v); $display("CHECK %0s %h", n, v); end endtask
  task show(input [8*12-1:0] n, input [15:0] x); $display("CHECK %0s %h", n, x); endtask

  // ---- transmit: preamble, fb[0..fn-1] (and the FCS unless nofcs), at 100 or 10 Mb/s
  reg [7:0] fb [0:1599];
  integer fn = 0;
  reg ten = 1'b0, badfcs = 1'b0;
  function [31:0] crc_upd(input [31:0] c0, input [7:0] b);
    integer j;
    reg [31:0] x;
    begin x = c0 ^ {24'd0, b}; for (j = 0; j < 8; j = j + 1) x = x[0] ? ((x >> 1) ^ 32'hEDB88320) : (x >> 1); crc_upd = x; end
  endfunction
  task pad_fcs(input integer padto);
    integer i;
    reg [31:0] cc;
    begin
      while (fn < padto) begin fb[fn] = 8'h00; fn = fn + 1; end
      cc = 32'hFFFFFFFF; for (i = 0; i < fn; i = i + 1) cc = crc_upd(cc, fb[i]); cc = ~cc;
      if (badfcs) cc = ~cc;
      {fb[fn + 3], fb[fn + 2], fb[fn + 1], fb[fn]} = cc; fn = fn + 4;
    end
  endtask
  task dib(input [1:0] x); integer k; begin txd = x; for (k = 0; k < (ten ? 10 : 1); k = k + 1) begin @(posedge refclk); #1; end end endtask
  task send;
    integer i, j;
    reg [7:0] b;
    begin
      @(posedge refclk); #1;
      txen = 1'b1;
      for (i = 0; i < 8; i = i + 1) begin b = (i < 7) ? 8'h55 : 8'hD5; for (j = 0; j < 4; j = j + 1) dib({b[2 * j + 1], b[2 * j]}); end
      for (i = 0; i < fn; i = i + 1) begin b = fb[i]; for (j = 0; j < 4; j = j + 1) dib({b[2 * j + 1], b[2 * j]}); end
      txen = 1'b0; txd = 2'b00;
    end
  endtask
  task eth(input [47:0] dst, input [15:0] ty);
    begin fn = 14; {fb[0], fb[1], fb[2], fb[3], fb[4], fb[5]} = dst; {fb[6], fb[7], fb[8], fb[9], fb[10], fb[11]} = 48'h02000000000A; {fb[12], fb[13]} = ty; end
  endtask
  task arp_req(input [31:0] tip);
    begin
      eth(48'hFFFFFFFFFFFF, 16'h0806);
      {fb[14], fb[15], fb[16], fb[17], fb[18], fb[19], fb[20], fb[21]} = 64'h0001080006040001;
      {fb[22], fb[23], fb[24], fb[25], fb[26], fb[27]} = 48'h02000000000A; {fb[28], fb[29], fb[30], fb[31]} = 32'hC0A8010A;
      {fb[32], fb[33], fb[34], fb[35], fb[36], fb[37]} = 48'd0; {fb[38], fb[39], fb[40], fb[41]} = tip; fn = 42;
      pad_fcs(60);
    end
  endtask
  function [15:0] cks(input integer st, input integer len);
    integer j;
    reg [31:0] s;
    begin
      s = 0;
      for (j = 0; j < len; j = j + 2) s = s + {fb[st + j], (j + 1 < len) ? fb[st + j + 1] : 8'h00};
      s = s[15:0] + s[31:16]; s = s[15:0] + s[31:16];
      cks = ~s[15:0];
    end
  endfunction
  // IPv4 to the PC: protocol, payload length (after the 20-byte header), IHL words (5, or 6 with options)
  task ip(input [7:0] proto, input integer plen, input integer ihl);
    integer h;
    begin
      eth(48'h020000000001, 16'h0800);
      h = 4 * ihl;
      fb[14] = {4'd4, ihl[3:0]}; fb[15] = 8'h00; {fb[16], fb[17]} = h + plen; {fb[18], fb[19]} = 16'h0042; {fb[20], fb[21]} = 16'h0000;
      fb[22] = 8'd64; fb[23] = proto; {fb[24], fb[25]} = 16'h0000;
      {fb[26], fb[27], fb[28], fb[29]} = 32'hC0A8010A; {fb[30], fb[31], fb[32], fb[33]} = 32'hC0A80101;
      if (ihl == 6) {fb[34], fb[35], fb[36], fb[37]} = 32'h01010100;
      {fb[24], fb[25]} = cks(14, h);
      fn = 14 + h;
    end
  endtask
  task ping;
    integer i;
    begin
      ip(8'd1, 40, 5);
      fb[34] = 8'd8; fb[35] = 8'd0; {fb[36], fb[37]} = 16'h0000; {fb[38], fb[39]} = 16'h1234; {fb[40], fb[41]} = 16'h0007;
      for (i = 0; i < 32; i = i + 1) fb[42 + i] = i;
      {fb[36], fb[37]} = cks(34, 40); fn = 74;
      pad_fcs(60);
    end
  endtask
  task udp7;
    begin
      ip(8'd17, 13, 5);
      {fb[34], fb[35]} = 16'd40000; {fb[36], fb[37]} = 16'd7; {fb[38], fb[39]} = 16'd13; {fb[40], fb[41]} = 16'h0000;
      {fb[42], fb[43], fb[44], fb[45], fb[46]} = "hello"; fn = 47;
      pad_fcs(60);
    end
  endtask

  // ---- receive: the di-bits of CRS_DV before the preamble, the bytes, RXER. Di-bits are taken at every edge (100 Mb/s) or every tenth
  // (10 Mb/s); after the SFD a frame ends only when CRS_DV is low at two di-bits in a row (the PHY toggles it at the end of a frame).
  integer rcount = 0, st = 0, rj = 0, rn = 0, lead = 0, ph = 0;
  reg rx10 = 1'b0, rer = 1'b0, prev = 1'b0, lowp = 1'b0;
  reg [7:0] rcur, rb0, rb12, rb13;
  always @(posedge refclk) begin
    if (!drv || (st == 0 && c !== 1'b1)) begin
      st = 0; rn = 0; lead = 0; rer = 1'b0; ph = 0; prev = 1'b0; lowp = 1'b0;
    end else begin
      if (!prev) ph = 0;
      prev = 1'b1;
      if (ph == 0 && c !== 1'b1 && (lowp || st != 2)) begin
        rcount = rcount + 1; $display("RX %0d bytes lead %0d rxer %0d type %h%h", rn, lead, rer, rb12, rb13);
        st = 0; rn = 0; lead = 0; rer = 1'b0; prev = 1'b0; lowp = 1'b0;
      end else if (ph == 0) begin
        lowp = (c !== 1'b1);
        if (e === 1'b1) rer = 1'b1;
        if (st == 0) begin if (d == 2'b00) lead = lead + 1; else if (d == 2'b01) st = 1; end
        else if (st == 1) begin if (d == 2'b11) begin st = 2; rj = 0; rcur = 0; end end
        else begin
          rcur[2 * rj] = d[0]; rcur[2 * rj + 1] = d[1]; rj = rj + 1;
          if (rj == 4) begin if (rn == 12) rb12 = rcur; if (rn == 13) rb13 = rcur; rn = rn + 1; rj = 0; rcur = 0; end
        end
      end
      ph = rx10 ? ((ph == 9) ? 0 : ph + 1) : 0;
    end
  end

  task wait_us(input integer n); begin #(n * 1000); end endtask
  integer i;
  initial begin
    if (SEQ == 1) begin
      // the link only: cable in, reset 100 us, then reg 1, 5, 31 after the link time
      phy.cable = 1; wait_us(100); rstn = 1'b1;
      if (TIMING) begin #1499000000; chk("r1_before", 5'd1); #2000000; end else wait_us(25);
      chk("r1", 5'd1); chk("r1", 5'd1); chk("r5", 5'd5); chk("r31", 5'd31);
      $finish;
    end
    // reset values with the cable out (ETH_RSTN low only 50 us: warned); a read at the reset's release gets no answer (warned)
    wait_us(50); rstn = 1'b1; chk("r2_early", 2);
    chk("r0", 0); chk("r1", 1); chk("r2", 2); chk("r3", 3); chk("r4", 4); chk("r5", 5); chk("r6", 6); chk("r17", 17); chk("r18", 18);
    chk("r26", 26); chk("r27", 27); chk("r29", 29); chk("r30", 30); chk("r31", 31); chk("r7", 7); chk("r16", 16);
    // R/W, read-only and unsupported writes
    wr(1, 2, 16'h1234); chk("r2_wr", 2);
    wr(1, 1, 16'h0000); chk("r1_wr", 1);
    wr(1, 4, 16'hFFFF); chk("r4_wr", 4); wr(1, 4, 16'h01E1);
    wr(1, 7, 16'h0000); chk("r7_wr", 7);
    wr(1, 31, 16'hFFFF); chk("r31_wr", 31); wr(1, 31, 16'h0040);
    // a new PHY address takes effect at once; the old one is ignored
    wr(1, 18, 16'h40E3); rd(1, 18, v); show("r18_old", v); rd(3, 18, v); show("r18_new", v); wr(3, 18, 16'h40E1);
    // primary interrupts: every source masked in; cable in gives ENERGYON (it had fallen), AN complete, page received
    wr(1, 30, 16'h00FE); show("nint_idle", intn);
    phy.cable = 1; wait_us(25);
    show("nint_link", intn);
    chk("r29_link", 29); chk("r29_again", 29); show("nint_read", intn);
    chk("r1_link", 1); chk("r1_link2", 1); chk("r5_link", 5); chk("r6_link", 6); chk("r6_again", 6); chk("r31_link", 31); chk("r17_link", 17);
    // cable out: link down (INT4), reg 1 latched low
    phy.cable = 0; wait_us(1); show("nint_down", intn); chk("r29_down", 29); chk("r1_down", 1); chk("r1_down2", 1);
    wait_us(30); chk("r17_out", 17);
    // alternate interrupts: a source stays flagged until written with 1 when its condition is gone
    wr(1, 17, 16'h0040); phy.cable = 1; wait_us(25); chk("r29_alt", 29); show("nint_alt", intn);
    wr(1, 29, 16'h00C2); chk("r29_altkeep", 29);
    phy.cable = 0; wait_us(30); chk("r29_altdn", 29); chk("r29_altdn2", 29);
    wr(1, 29, 16'h00C2); chk("r29_altw1", 29); show("nint_altw1", intn);
    phy.cable = 1; wait_us(25); chk("r29_altup", 29);
    wr(1, 29, 16'h0010); chk("r29_altw2", 29);
    wr(1, 30, 16'h0000); show("nint_masked", intn);
    wr(1, 17, 16'h0002);
    // forced modes (AN off)
    wr(1, 0, 16'h2100); wait_us(25); chk("r31_f100fd", 31); chk("r1_f100fd", 1); chk("r1_f100fd2", 1);
    wr(1, 0, 16'h0000); wait_us(25); chk("r31_f10hd", 31); chk("r1_f10hd", 1); chk("r1_f10hd2", 1);
    // no common mode: reg 4 advertises nothing
    wr(1, 4, 16'h0001); wr(1, 0, 16'h1200); wait_us(25); chk("r1_none", 1); chk("r1_none2", 1);
    wr(1, 4, 16'h01E1); wr(1, 0, 16'h1200); wait_us(25); chk("r1_back", 1); chk("r1_back2", 1);
    // soft reset: NASR bits (27.11, 18) kept, the rest reset; 0.15 reads 1 until done
    wr(1, 27, 16'hA800); wr(1, 2, 16'h4321); wr(1, 0, 16'h8000);
    wait_us(6); chk("r0_srdone", 0); chk("r27_sr", 27); chk("r2_sr", 2); chk("r18_sr", 18); chk("r17_sr", 17);
    wr(1, 27, 16'h0000); wait_us(25);
    // RX from the file: 1 good, 2 bad FCS, 3 RXER from byte 20 (100 Mb/s, or 10 Mb/s with partner 10fd/10hd)
    rd(1, 31, v); rx10 = (v[3:2] != 2'b10); ten = rx10;
    phy.rxn = 3; wait_us(rx10 ? 400 : 40);
    chk("r26_rxer", 26);
    // TX: ARP request, ping, UDP port 7 (answered); IP options, bad FCS (not answered); a runt, two frames with a short gap, an oversize frame
    arp_req(32'hC0A80101); send; wait_us(rx10 ? 300 : 30);
    ping; send; wait_us(rx10 ? 300 : 30);
    udp7; send; wait_us(rx10 ? 300 : 30);
    ip(8'd1, 40, 6); fb[38] = 8'd8; fn = 78; pad_fcs(60); send; wait_us(rx10 ? 100 : 10);
    badfcs = 1'b1; arp_req(32'hC0A80101); send; badfcs = 1'b0; wait_us(rx10 ? 100 : 10);
    eth(48'h020000000001, 16'h88B5); fn = 30; pad_fcs(0); send;
    #(TIMING ? 1000 : 200);
    eth(48'h020000000001, 16'h88B5); fn = 60; pad_fcs(0); send; wait_us(rx10 ? 100 : 10);
    eth(48'h020000000001, 16'h88B5); for (i = 14; i < 1530; i = i + 1) fb[i] = i; fn = 1530; pad_fcs(0); send; wait_us(rx10 ? 100 : 10);
    // loopback: the frame comes back
    wr(1, 0, 16'h7100); arp_req(32'hC0A80101); send; wait_us(rx10 ? 200 : 20); wr(1, 0, 16'h3100); wait_us(25);
    // isolate: outputs off, TX ignored; power down: link down, TX ignored
    wr(1, 0, 16'h3500); wait_us(1); show("drv_iso", drv); arp_req(32'hC0A80101); send; wr(1, 0, 16'h3100); wait_us(1); show("drv_back", drv);
    wr(1, 0, 16'h3900); wait_us(1); chk("r1_pd", 1); chk("r1_pd2", 1); arp_req(32'hC0A80101); send; wr(1, 0, 16'h3100); wait_us(25); chk("r1_pu", 1); chk("r1_pu2", 1);
    // a frame due while the cable is out: dropped
    phy.cable = 0; wait_us(1); phy.rxn = 4; wait_us(5);
    // an SMI frame to another address; MDIO driven by both; MDC too fast
    rd(5'd9, 2, v); show("r2_addr9", v);
    keep = 1'b1; mdo_m = 1'b1; rd(5'd1, 2, v); keep = 1'b0; mdoe_m = 1'b0;
    repeat (4) begin #50 mdc = 1'b1; #50 mdc = 1'b0; end
    show("rx_count", rcount);
    $finish;
  end
endmodule
