// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Direct test of the Quad-SPI flash model (report 67 section 3.9, `core/tests/qspi.rs`): a driver that clocks `similera_qspi_flash` at
// 25 MHz in mode 0 and prints "CHECK <name> <value>" lines the test compares. `CHIP: 0 S25FL128S, 1 S25FL127S. The image img.bin holds
// 00h..0Fh at 400000h.
`timescale 1ns/1ps
module tb;
  reg sck = 1'b0, csn = 1'b1;
  reg [3:0] dd = 4'b1111, de = 4'b1101;
  wire dq0, dq1, dq2, dq3;
  assign dq0 = de[0] ? dd[0] : 1'bz;
  assign dq1 = de[1] ? dd[1] : 1'bz;
  assign dq2 = de[2] ? dd[2] : 1'bz;
  assign dq3 = de[3] ? dd[3] : 1'bz;
  similera_qspi_flash #(.IMAGE("img.bin"), .JNL("t.jnl"), .LOG("t.log"), .CHIP(`CHIP)) f (.sck(sck), .csn(csn), .dq0(dq0), .dq1(dq1), .dq2(dq2), .dq3(dq3));
  integer i, s, n;
  reg [7:0] b, b2;
  reg [8*8-1:0] id;
  task clk; begin #10 sck = 1'b1; #20 sck = 1'b0; #10; end endtask
  task tx1(input [7:0] v); begin de = 4'b1101; dd[3:2] = 2'b11; for (i = 7; i >= 0; i = i - 1) begin dd[0] = v[i]; clk; end end endtask
  task tx2(input [7:0] v); begin de = 4'b1111; dd[3:2] = 2'b11; for (i = 3; i >= 0; i = i - 1) begin dd[1:0] = {v[2*i+1], v[2*i]}; clk; end end endtask
  task tx4(input [7:0] v); begin de = 4'b1111; dd = v[7:4]; clk; dd = v[3:0]; clk; end endtask
  task rx1(output [7:0] v); begin de = 4'b1100; dd[3:2] = 2'b11; for (i = 7; i >= 0; i = i - 1) begin #10 sck = 1'b1; v[i] = dq1; #20 sck = 1'b0; #10; end end endtask
  task rx2(output [7:0] v); begin de = 4'b1100; dd[3:2] = 2'b11; for (i = 3; i >= 0; i = i - 1) begin #10 sck = 1'b1; v[2*i+1] = dq1; v[2*i] = dq0; #20 sck = 1'b0; #10; end end endtask
  task rx4(output [7:0] v); begin de = 4'b0000; #10 sck = 1'b1; v[7:4] = {dq3, dq2, dq1, dq0}; #20 sck = 1'b0; #10; #10 sck = 1'b1; v[3:0] = {dq3, dq2, dq1, dq0}; #20 sck = 1'b0; #10; end endtask
  task dummy(input integer k, input [3:0] keep); begin de = keep; dd[3:2] = 2'b11; repeat (k) clk; end endtask
  task lo; begin #20 csn = 1'b0; #10; end endtask
  task hi; begin #10 csn = 1'b1; de = 4'b1101; dd = 4'b1111; #60; end endtask
  task a1(input [23:0] a); begin tx1(a[23:16]); tx1(a[15:8]); tx1(a[7:0]); end endtask
  task cmd1(input [7:0] o); begin lo; tx1(o); hi; end endtask
  task rd1(input [7:0] o, output [7:0] v); begin lo; tx1(o); rx1(v); hi; end endtask
  task wren; cmd1(8'h06); endtask
  task waitwip; begin b2 = 8'h01; while (b2[0]) rd1(8'h05, b2); end endtask
  task wrr2(input [7:0] s1, input [7:0] c1); begin wren; lo; tx1(8'h01); tx1(s1); tx1(c1); hi; waitwip; end endtask
  task check(input [8*16-1:0] what, input [31:0] v); begin $display("CHECK %0s %0h", what, v); end endtask
  // the sum of n bytes of a read in each form
  task read1(input [7:0] o, input [23:0] a, input integer dum, input integer k); begin lo; tx1(o); a1(a); dummy(dum, 4'b1100); s = 0; repeat (k) begin rx1(b); s = s + b; end hi; end endtask
  task read4b(input [7:0] o, input [31:0] a, input integer dum); begin lo; tx1(o); tx1(a[31:24]); a1(a[23:0]); dummy(dum, 4'b1100); s = 0; repeat (16) begin rx1(b); s = s + b; end hi; end endtask
  task dor(input [23:0] a, input integer dum); begin lo; tx1(8'h3B); a1(a); dummy(dum, 4'b1100); s = 0; repeat (16) begin rx2(b); s = s + b; end hi; end endtask
  task qor(input [23:0] a, input integer dum, input integer k); begin lo; tx1(8'h6B); a1(a); dummy(dum, 4'b0000); s = 0; repeat (k) begin rx4(b); s = s + b; end hi; end endtask
  task dior(input [23:0] a, input integer dum); begin lo; tx1(8'hBB); tx2(a[23:16]); tx2(a[15:8]); tx2(a[7:0]); tx2(8'h00); dummy(dum, 4'b1100); s = 0; repeat (16) begin rx2(b); s = s + b; end hi; end endtask
  task qior(input [23:0] a, input [7:0] m, input integer dum); begin lo; tx1(8'hEB); tx4(a[23:16]); tx4(a[15:8]); tx4(a[7:0]); tx4(m); dummy(dum, 4'b0000); s = 0; repeat (16) begin rx4(b); s = s + b; end hi; end endtask
  task qcont(input [23:0] a, input [7:0] m, input integer dum); begin lo; tx4(a[23:16]); tx4(a[15:8]); tx4(a[7:0]); tx4(m); dummy(dum, 4'b0000); s = 0; repeat (16) begin rx4(b); s = s + b; end hi; end endtask
  task pp1(input [23:0] a, input [7:0] v); begin wren; lo; tx1(8'h02); a1(a); tx1(v); hi; waitwip; end endtask
  task rdb(input [23:0] a, output [7:0] v); begin lo; tx1(8'h03); a1(a); rx1(v); hi; end endtask
  integer lc;
  initial begin
    // ---- IDs: RDID with the ID-CFI space, READ_ID, RES
    lo; tx1(8'h9F); id = 0; for (n = 0; n < 8'h52; n = n + 1) begin rx1(b);
      if (n < 8) id = {id[55:0], b};
      if (n == 8'h10 || n == 8'h11 || n == 8'h12 || n == 8'h2D || n == 8'h31 || n == 8'h50 || n == 8'h51) $display("CHECK cfi%02h %0h", n[7:0], b);
    end hi;
    $display("CHECK rdid %016h", id);
    lo; tx1(8'h90); a1(24'h0); rx1(b); rx1(b2); hi; check("read_id", {b, b2});
    lo; tx1(8'h90); a1(24'h1); rx1(b); rx1(b2); hi; check("read_id1", {b, b2});
    lo; tx1(8'hAB); a1(24'h0); rx1(b); hi; check("res", b);
    // ---- reads with QUAD = 0, LC = 00
    read1(8'h03, 24'h400000, 0, 16); check("read", s);
    read1(8'h0B, 24'h400000, 8, 16); check("fast", s);
    dor(24'h400000, 8); check("dor", s);
    dior(24'h400000, `CHIP == 1 ? 4 : 0); check("dior", s);
    qor(24'h400000, 8, 2); check("qor_q0", s);
    read4b(8'h13, 32'h00400000, 0); check("read4", s);
    read4b(8'h0C, 32'h00400000, 8); check("fast4", s);
    // BAR: EXTADD makes 03h take a 4-byte address; BRAC then 01h writes BAR
    lo; tx1(8'h17); tx1(8'h80); hi; rd1(8'h16, b); check("bar", b);
    read4b(8'h03, 32'h00400000, 0); check("read_ext", s);
    lo; tx1(8'h17); tx1(8'h00); hi;
    cmd1(8'hB9); lo; tx1(8'h01); tx1(8'h80); hi; rd1(8'h16, b); check("brac", b);
    lo; tx1(8'h17); tx1(8'h00); hi; rd1(8'h16, b); check("bar0", b);
    // HOLD#: DQ3 low for four clocks in the middle of a READ
    lo; tx1(8'h03); a1(24'h400000); rx1(b);
    de = 4'b1100; dd[3] = 1'b0; #5; repeat (4) clk; dd[3] = 1'b1; #5;
    rx1(b2); hi; check("hold", {b, b2});
    // ---- QUAD = 1, then the latency codes
    wrr2(8'h00, 8'h02); rd1(8'h35, b); check("cr1", b);
    qor(24'h400000, 8, 16); check("qor", s);
    qior(24'h400000, 8'h00, 4); check("qior", s);
    for (lc = 0; lc < 4; lc = lc + 1) begin
      wrr2(8'h00, {lc[1:0], 6'h02});
      read1(8'h0B, 24'h400000, lc == 3 ? 0 : 8, 16); $display("CHECK lc%0d_fast %0h", lc, s);
      dor(24'h400000, lc == 3 ? 0 : 8); $display("CHECK lc%0d_dor %0h", lc, s);
      qor(24'h400000, lc == 3 ? 0 : 8, 16); $display("CHECK lc%0d_qor %0h", lc, s);
      dior(24'h400000, lc == 3 ? 0 : lc == 2 ? 2 : lc == 1 ? 1 : (`CHIP == 1 ? 4 : 0)); $display("CHECK lc%0d_dior %0h", lc, s);
      qior(24'h400000, 8'h00, lc == 3 ? 1 : lc == 2 ? 5 : 4); $display("CHECK lc%0d_qior %0h", lc, s);
    end
    // WRR's 8-bit form with QUAD = 1 is not done
    wren; lo; tx1(8'h01); tx1(8'h00); hi; waitwip; rd1(8'h35, b); check("wrr8_cr1", b);
    wrr2(8'h00, 8'h02);
    // continuous read: A0h, a frame with no instruction, then MBR (FFh for 8 clocks), then a plain READ
    qior(24'h400000, 8'hA0, 4); check("cont1", s);
    qcont(24'h400000, 8'hA0, 4); check("cont2", s);
    lo; tx4(8'hFF); tx4(8'hFF); tx4(8'hFF); tx4(8'hFF); hi;
    read1(8'h03, 24'h400000, 0, 16); check("after_mbr", s);
    // ---- program: wrap at FFFFFFh, wrap in the page, the AND of old and new; the time
    pp1(24'hFFFFFF, 8'h11); pp1(24'h000000, 8'h22);
    lo; tx1(8'h03); a1(24'hFFFFFF); rx1(b); rx1(b2); hi; check("wrap", {b, b2});
    wren; lo; tx1(8'h02); a1(24'h4001FE); tx1(8'h01); tx1(8'h02); tx1(8'h03); tx1(8'h04); hi; waitwip;
    rdb(24'h4001FE, b); rdb(24'h4001FF, b2); check("ppwrap_hi", {b, b2});
    rdb(24'h400100, b); rdb(24'h400101, b2); check("ppwrap_lo", {b, b2});
    pp1(24'h400101, 8'h0F); rdb(24'h400101, b); check("and", b);
    // ---- erase: P4E in a parameter sector, P4E outside (not done), SE
    pp1(24'h001000, 8'h55); wren; lo; tx1(8'h20); a1(24'h001000); hi; waitwip; rdb(24'h001000, b); check("p4e", b);
    wren; lo; tx1(8'h20); a1(24'h400000); hi; waitwip; rdb(24'h400000, b); check("p4e_no", b);
    rd1(8'h05, b); check("p4e_no_sr1", b);
    wren; lo; tx1(8'hD8); a1(24'h400000); hi; waitwip; read1(8'h03, 24'h400000, 0, 16); check("se", s);
    // ---- protection: BP = 001 protects the top 64th; BE not done; P_ERR, WRDI with only the error, CLSR; E_ERR
    pp1(24'h400000, 8'h5A);
    wrr2(8'h04, 8'h02);
    wren; lo; tx1(8'h60); hi; waitwip; rdb(24'h400000, b); check("be_no", b);
    rd1(8'h05, b); check("be_no_sr1", b);
    wren; lo; tx1(8'h02); a1(24'hFFFF00); tx1(8'h00); hi; rd1(8'h05, b); check("perr", b);
    cmd1(8'h04); rd1(8'h05, b); check("wrdi_err", b);
    cmd1(8'h30); rd1(8'h05, b); check("clsr", b);
    wren; lo; tx1(8'hD8); a1(24'hFF0000); hi; rd1(8'h05, b); check("eerr", b);
    cmd1(8'h30); rd1(8'h05, b); check("clsr2", b);
    // ---- WP# with SRWD = 1 and QUAD = 0: WRR rejected; WP# high: accepted
    wrr2(8'h80, 8'h00); rd1(8'h05, b); check("srwd", b);
    wren; lo; tx1(8'h01); tx1(8'h00); tx1(8'h02); de[2] = 1'b1; dd[2] = 1'b0; #10 csn = 1'b1; #60; de = 4'b1101; dd = 4'b1111; waitwip;
    rd1(8'h05, b); rd1(8'h35, b2); check("wp", {b, b2});
    wrr2(8'h00, 8'h02); rd1(8'h05, b); rd1(8'h35, b2); check("wp_off", {b, b2});
    // ---- RESET during a program; WRR's end clears WEL
    wren; lo; tx1(8'h02); a1(24'h400200); tx1(8'h00); hi; cmd1(8'hF0); rd1(8'h05, b); check("reset", b);
    wrr2(8'h00, 8'h02); rd1(8'h05, b); check("wrr_wel", b);
    // ---- TBPROT (OTP) moves the protection to the bottom; FREEZE keeps BP
    wrr2(8'h04, 8'h22); wren; lo; tx1(8'h02); a1(24'h000100); tx1(8'h00); hi; rd1(8'h05, b); check("tbprot", b);
    cmd1(8'h30);
    wrr2(8'h04, 8'h23); wrr2(8'h00, 8'h23); rd1(8'h05, b); rd1(8'h35, b2); check("freeze", {b, b2});
    // registers: RDSR2
    rd1(8'h07, b); check("sr2", b);
    // a DDR instruction: warned on the 128S, not a command on the 127S
    lo; tx1(8'h0D); a1(24'h400000); hi;
    #100 $finish;
  end
endmodule
