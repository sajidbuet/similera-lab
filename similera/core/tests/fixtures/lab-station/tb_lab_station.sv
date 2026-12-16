`timescale 1ns/1ps
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// tb_lab_station.sv -- self-checking testbench for Lab station (Run Simulation; Icarus Verilog). Writes tb_lab_station.vcd with a few slow board
// pins only (the whole design over 45 ms would make a very large file).
//
// The design runs in SIMILERA's 320x240 simulation video mode (SIM = 1: a pixel every 10 ns clock, 360 x 250 = 90 000 clocks a frame) with
// no card in the slot and a blank flash, so the alarm keeps its default of 30. The sensors are not modelled: the buses read their pull-ups
// (no answer), the accelerometer reads 0. The card, the flash and the Ethernet are checked by SIMILERA's board-simulation tests instead.
//
// Checks:
//   1. VGA timing: HSYNC every 360 clocks, low for 16; VSYNC every 90 000 clocks, low for 720 (two lines). The picture has several colours.
//   2. 7-segment scan: never two digits on at once.
//   3. LEDs and buttons: tile 1 selected at the start (LD15..13 = 1); BTNR pressed for two frames selects tile 2; LD11 off (no logo read).
//   4. Serial line (115 200 baud, 868 clocks a bit): the first CSV line, "LS,F00015,X+000,Y+000,Z+000,...,A30" and CR LF.
// The run ends with "TB RESULT: PASS (n checks)" or "TB RESULT: FAIL (n errors of m checks)", or at the 80 ms time limit.
module tb_lab_station;
  logic clk = 1'b0;
  always #5 clk = ~clk;                                       // CLK100MHZ

  logic [15:0] sw = 16'h0000;
  logic btnc = 0, btnu = 0, btnd = 0, btnl = 0, btnr = 0;
  wire  [15:0] led;
  wire  led16_r, led16_g, led16_b, led17_r, led17_g, led17_b;
  wire  ca, cb, cc, cd, ce, cf, cg, dp;
  wire  [7:0] an;
  wire  [3:0] vga_r, vga_g, vga_b;
  wire  vga_hs, vga_vs, uart_tx;
  wire  ps2_clk, ps2_data, tmp_scl, tmp_sda, acl_sclk, acl_mosi, acl_csn, m_clk, m_lrsel, aud_pwm, aud_sd;
  wire  sd_reset, sd_sck, sd_cmd, qspi_csn;
  wire  [3:0] sd_dat, qspi_dq, ja;
  wire  eth_refclk, eth_rstn, eth_txen, eth_mdc, eth_mdio;
  wire  [1:0] eth_txd;
  // the open-drain and read-only lines float high as on the board (pull-ups; no card, no keyboard, no sensor answering, a blank flash)
  pullup (ps2_clk);  pullup (ps2_data); pullup (tmp_sda); pullup (eth_mdio);
  pullup (sd_dat[0]); pullup (sd_dat[1]); pullup (sd_dat[2]);
  pullup (qspi_dq[1]);

  lab_station #(.SIM(1), .XADC_EXT(0), .FLASH_WR(0)) dut (
    .CLK100MHZ(clk), .CPU_RESETN(1'b1), .SW(sw), .BTNC(btnc), .BTNU(btnu), .BTND(btnd), .BTNL(btnl), .BTNR(btnr), .LED(led),
    .LED16_R(led16_r), .LED16_G(led16_g), .LED16_B(led16_b), .LED17_R(led17_r), .LED17_G(led17_g), .LED17_B(led17_b),
    .CA(ca), .CB(cb), .CC(cc), .CD(cd), .CE(ce), .CF(cf), .CG(cg), .DP(dp), .AN(an),
    .VGA_R(vga_r), .VGA_G(vga_g), .VGA_B(vga_b), .VGA_HS(vga_hs), .VGA_VS(vga_vs), .UART_RXD_OUT(uart_tx), .UART_TXD_IN(1'b1),
    .PS2_CLK(ps2_clk), .PS2_DATA(ps2_data), .TMP_SCL(tmp_scl), .TMP_SDA(tmp_sda),
    .ACL_SCLK(acl_sclk), .ACL_MOSI(acl_mosi), .ACL_CSN(acl_csn), .ACL_MISO(1'b0), .M_CLK(m_clk), .M_LRSEL(m_lrsel), .M_DATA(1'b0),
    .AUD_PWM(aud_pwm), .AUD_SD(aud_sd), .SD_RESET(sd_reset), .SD_SCK(sd_sck), .SD_CMD(sd_cmd), .SD_DAT(sd_dat),
    .QSPI_CSN(qspi_csn), .QSPI_DQ(qspi_dq), .ETH_REFCLK(eth_refclk), .ETH_RSTN(eth_rstn), .ETH_TXEN(eth_txen), .ETH_MDC(eth_mdc),
    .ETH_TXD(eth_txd), .ETH_CRSDV(1'b0), .ETH_RXERR(1'b0), .ETH_INTN(1'b1), .ETH_RXD(2'b00), .ETH_MDIO(eth_mdio),
    .JA(ja), .JD(4'b0000), .XA1_P(1'b0), .XA1_N(1'b0));

  initial begin $dumpfile("tb_lab_station.vcd"); $dumpvars(0, led, an, vga_vs, uart_tx, btnr); end   // slow pins only: a full dump passes 200 MB

  initial $timeformat(-3, 3, " ms", 0);                    // %t in milliseconds
  int checks = 0, errors = 0;
  task automatic check(input bit ok, input string what);
    checks++;
    if (!ok) begin errors++; $display("ERROR: %s (t=%0t)", what, $time); end
  endtask

  // ---- 1. VGA timing, measured in clocks, and the colours of the picture
  localparam longint HT = 360, HSW = 16, VT = 360 * 250, VSW = 360 * 2;
  longint cyc = 0;
  always @(posedge clk) cyc <= cyc + 1;
  longint hs_fall = -1, vs_fall = -1;
  int hs_n = 0, vs_n = 0, hs_bad = 0, vs_bad = 0;
  logic hs_q = 1'b1, vs_q = 1'b1;
  bit colour_seen [4096];
  always @(posedge clk) begin
    hs_q <= vga_hs; vs_q <= vga_vs;
    if (hs_q && !vga_hs) begin if (hs_fall >= 0 && cyc - hs_fall != HT) hs_bad++; hs_fall <= cyc; hs_n++; end
    if (!hs_q && vga_hs && hs_fall >= 0 && cyc - hs_fall != HSW) hs_bad++;
    if (vs_q && !vga_vs) begin if (vs_fall >= 0 && cyc - vs_fall != VT) vs_bad++; vs_fall <= cyc; vs_n++; end
    if (!vs_q && vga_vs && vs_fall >= 0 && cyc - vs_fall != VSW) vs_bad++;
    colour_seen[{vga_r, vga_g, vga_b}] = 1'b1;
  end

  // ---- 2. 7-segment scan
  int an_two = 0;
  always @(posedge clk) if ($countones(~an) > 1) an_two++;

  // ---- 4. serial line: a receiver sampling in the middle of each bit
  localparam int BIT = 868;
  byte line [$];
  bit  line_done = 0;
  initial begin : rx
    byte b;
    forever begin
      @(negedge uart_tx);
      repeat (BIT / 2) @(posedge clk);
      if (uart_tx == 1'b0) begin
        for (int i = 0; i < 8; i++) begin repeat (BIT) @(posedge clk); b[i] = uart_tx; end
        repeat (BIT) @(posedge clk);                          // the stop bit
        if (!line_done) begin line.push_back(b); if (b == 8'h0A) line_done = 1; end
      end
    end
  end

  // ---- the sequence
  string s;
  int ncol;
  initial begin
    // two frames: the picture, the start-up state
    repeat (2) @(negedge vga_vs);
    repeat (VT / 2) @(posedge clk);
    check(led[15:13] == 3'd1, $sformatf("tile 1 should be selected at the start (LD15..13 = %0d)", led[15:13]));
    check(led[11] == 1'b0, "LD11 (logo read from the card) should be off with no card");
    // BTNR for two frames (the buttons are read once a frame): tile 2
    btnr = 1'b1; repeat (2 * VT) @(posedge clk); btnr = 1'b0;
    repeat (VT) @(posedge clk);
    check(led[15:13] == 3'd2, $sformatf("BTNR should select tile 2 (LD15..13 = %0d)", led[15:13]));
    check(dut.sel_t == 3'd1, $sformatf("sel_t = %0d, expected 1", dut.sel_t));
    // VGA, colours and the 7-segment after five frames
    ncol = 0; foreach (colour_seen[i]) if (colour_seen[i]) ncol++;
    check(hs_n > 1000 && hs_bad == 0, $sformatf("HSYNC: %0d pulses, %0d with a wrong period or width", hs_n, hs_bad));
    check(vs_n >= 4 && vs_bad == 0, $sformatf("VSYNC: %0d pulses, %0d with a wrong period or width", vs_n, vs_bad));
    check(ncol >= 4, $sformatf("the picture has %0d colours, at least 4 expected", ncol));
    check(an_two == 0, $sformatf("7-segment: two digits on at once in %0d clocks", an_two));
    // the first serial line (demo second 1 = frame 15)
    fork
      begin wait (line_done); end
      begin #60_000_000; end
    join_any
    disable fork;
    s = "";
    foreach (line[i]) if (line[i] != 8'h0D && line[i] != 8'h0A) s = $sformatf("%s%c", s, line[i]);
    check(line_done && line.size() == 58, $sformatf("serial line: %0d characters received, 58 expected", line.size()));
    if (line.size() >= 56) begin
      check(s.substr(0, 27) == "LS,F00015,X+000,Y+000,Z+000,", $sformatf("serial line starts \"%s\"", s.substr(0, 27)));
      check(s.substr(52, 55) == ",A30", $sformatf("serial line ends \"%s\", expected \",A30\" (the default alarm)", s.substr(52, 55)));
    end
    if (line.size() == 58) check(line[56] == 8'h0D && line[57] == 8'h0A, "serial line: CR LF expected at the end");
    $display("serial: %s", s);
    if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
    else $display("TB RESULT: FAIL (%0d errors of %0d checks)", errors, checks);
    $finish;
  end
  initial begin #80_000_000; $display("ERROR: time limit 80 ms reached"); $display("TB RESULT: FAIL (time limit, %0d errors of %0d checks)", errors + 1, checks + 1); $finish; end
endmodule
