`timescale 1ns/1ps
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// tb_logo_breaker.sv -- self-checking testbench for Logo breaker (Run Simulation; Icarus Verilog). Writes tb_logo_breaker.vcd with a few slow board
// pins only (the whole design over 40 ms would make a very large file).
//
// The design runs in SIMILERA's 320x240 simulation video mode (SIM = 1: a pixel every 10 ns clock, 90 000 clocks a frame) with no card in the
// slot, so the wall is the built-in logo. Autopilot is on (SW14). The sensors are not modelled: the buses read their pull-ups (no answer), the
// accelerometer reads 0. The card, the flash and the Ethernet are checked by SIMILERA's board-simulation tests instead.
//
// Checks:
//   1. VGA timing: HSYNC every 360 clocks, low for 16; VSYNC every 90 000 clocks, low for 720 (two lines).
//   2. 7-segment scan: never two digits on at once; digit 0 (right) shows "0" (the score); all lit digits visited.
//   3. LEDs: LD15..13 three lives, LD12..10 three missiles, LD8 off (no logo read from a card).
//   4. Game: the card start-up fails (no card), the built-in logo is copied, the game starts; the ball is served and moves; the autopilot
//      keeps the paddle under the ball.
//   5. Serial line (115 200 baud, 868 clocks a bit): the first line, "LB F00015 X+000 ... L3 V01" and CR LF (a demo second is 15 frames).
// The run ends with "TB RESULT: PASS (n checks)" or "TB RESULT: FAIL (n errors of m checks)", or at the 80 ms time limit.
module tb_logo_breaker;
  logic clk = 1'b0;
  always #5 clk = ~clk;                                       // CLK100MHZ

  logic [15:0] sw = 16'h4000;                                 // SW14: autopilot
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
  // the open-drain and read-only lines float high as on the board (pull-ups; no card, no keyboard, no sensor answering)
  pullup (ps2_clk);  pullup (ps2_data); pullup (tmp_sda); pullup (eth_mdio);
  pullup (sd_dat[0]); pullup (sd_dat[1]); pullup (sd_dat[2]);
  pullup (qspi_dq[1]);

  logo_breaker #(.SIM(1), .XADC_EXT(0), .FLASH_WR(0)) dut (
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

  initial begin $dumpfile("tb_logo_breaker.vcd"); $dumpvars(0, led, an, vga_vs, uart_tx, btnr); end   // slow pins only: a full dump passes 200 MB

  initial $timeformat(-3, 3, " ms", 0);                    // %t in milliseconds
  int checks = 0, errors = 0;
  task automatic check(input bit ok, input string what);
    checks++;
    if (!ok) begin errors++; $display("ERROR: %s (t=%0t)", what, $time); end
  endtask

  // ---- 1. VGA timing, measured in clocks over the first frames
  longint cyc = 0;
  always @(posedge clk) cyc <= cyc + 1;
  longint hs_fall = -1, vs_fall = -1;
  int hs_n = 0, vs_n = 0, hs_bad = 0, vs_bad = 0;
  logic hs_q = 1'b1, vs_q = 1'b1;
  always @(posedge clk) begin
    hs_q <= vga_hs; vs_q <= vga_vs;
    if (hs_q && !vga_hs) begin if (hs_fall >= 0 && cyc - hs_fall != 360) hs_bad++; hs_fall <= cyc; hs_n++; end
    if (!hs_q && vga_hs && hs_fall >= 0 && cyc - hs_fall != 16) hs_bad++;
    if (vs_q && !vga_vs) begin if (vs_fall >= 0 && cyc - vs_fall != 90000) vs_bad++; vs_fall <= cyc; vs_n++; end
    if (!vs_q && vga_vs && vs_fall >= 0 && cyc - vs_fall != 720) vs_bad++;
  end

  // ---- 2. 7-segment scan
  int an_two = 0, an_zero_bad = 0, an_zero_seen = 0;
  logic [7:0] an_seen = 8'h00;
  always @(posedge clk) begin
    if ($countones(~an) > 1) an_two++;
    an_seen <= an_seen | ~an;
    if (an == 8'b1111_1110) begin an_zero_seen++; if ({ca, cb, cc, cd, ce, cf, cg} != 7'b000_0001) an_zero_bad++; end
  end

  // ---- 5. serial line: a receiver sampling in the middle of each bit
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
  int by0, moved, want;
  initial begin
    // the card start-up fails (no card), the built-in logo is copied, the game starts
    fork
      begin wait (dut.gs == 3'd3); end
      begin #20_000_000; end
    join_any
    disable fork;
    check(dut.gs == 3'd3, $sformatf("the game did not start within 20 ms (state %0d)", dut.gs));
    check(dut.builtin == 1'b1 && dut.nocard == 1'b1 && dut.lerr == 3'd1, $sformatf("no card: built-in logo expected (builtin %0d, nocard %0d, lerr %0d)", dut.builtin, dut.nocard, dut.lerr));
    $display("game started at %0t (built-in logo)", $time);
    // VGA and the 7-segment, once enough frames have passed
    check(hs_n > 500 && hs_bad == 0, $sformatf("HSYNC: %0d pulses, %0d with a wrong period or width", hs_n, hs_bad));
    check(vs_n >= 3 && vs_bad == 0, $sformatf("VSYNC: %0d pulses, %0d with a wrong period or width", vs_n, vs_bad));
    check(an_two == 0, $sformatf("7-segment: two digits on at once in %0d clocks", an_two));
    check(an_zero_seen > 0 && an_zero_bad == 0, $sformatf("7-segment: digit 0 should show 0 (seen %0d clocks, %0d wrong)", an_zero_seen, an_zero_bad));
    check(an_seen[0] && an_seen[1] && an_seen[2] && an_seen[3], $sformatf("7-segment: score digits not all scanned (%b)", an_seen));
    // LEDs
    check(led[15:13] == 3'b111 && led[12:10] == 3'b111, $sformatf("LEDs: lives/missiles %b expected 111111", led[15:10]));
    check(led[8] == 1'b0, "LD8 (logo read from the card) should be off with no card");
    // the serve: the ball sits on the paddle for 30 frames, then moves
    wait (dut.stuck == 1'b0);
    by0 = dut.by;
    repeat (4) @(posedge dut.ftick);
    @(posedge clk);
    moved = (dut.by != by0);
    check(moved, $sformatf("the ball did not move after the serve (by %0d)", dut.by));
    want = dut.bx - 18; if (want < 2) want = 2; if (want > 278) want = 278;   // the paddle follows the ball, clamped to the walls
    check(dut.px - want <= 4 && want - dut.px <= 4, $sformatf("autopilot: paddle %0d not under the ball %0d", dut.px, dut.bx));
    // the first serial line
    fork
      begin wait (line_done); end
      begin #60_000_000; end
    join_any
    disable fork;
    s = "";
    foreach (line[i]) if (line[i] != 8'h0D && line[i] != 8'h0A) s = $sformatf("%s%c", s, line[i]);
    check(line_done && line.size() == 66, $sformatf("serial line: %0d characters received, 66 expected", line.size()));
    if (line.size() >= 64) begin
      check(s.substr(0, 9) == "LB F00015 ", $sformatf("serial line starts \"%s\", expected \"LB F00015 \"", s.substr(0, 9)));
      check(s.substr(10, 26) == "X+000 Y+000 Z+000", $sformatf("serial line tilt \"%s\" (accelerometer reads 0)", s.substr(10, 26)));
      check(s.substr(58, 63) == "L3 V01", $sformatf("serial line ends \"%s\", expected \"L3 V01\"", s.substr(58, 63)));
    end
    if (line.size() == 66) check(line[64] == 8'h0D && line[65] == 8'h0A, "serial line: CR LF expected at the end");
    $display("serial: %s", s);
    if (errors == 0) $display("TB RESULT: PASS (%0d checks)", checks);
    else $display("TB RESULT: FAIL (%0d errors of %0d checks)", errors, checks);
    $finish;
  end
  initial begin #80_000_000; $display("ERROR: time limit 80 ms reached"); $display("TB RESULT: FAIL (time limit, %0d errors of %0d checks)", errors + 1, checks + 1); $finish; end
endmodule
