// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// dm_qspi: four bytes kept in the Quad-SPI flash (own code, for SIMILERA's demos and tests; the SPI steps follow qspi-demo, report 67). Used
// unchanged by both samples: the Logo breaker keeps its high score there, the Lab station its calibration.
// The flash also holds configuration data, and its clock pin is the FPGA's configuration clock (CCLK), which user logic can drive only
// through the STARTUPE2 primitive's USRCCLKO input. Pins: QSPI_CSN (CS#, low-active), QSPI_DQ[0] (data to the flash), QSPI_DQ[1] (data
// from the flash), QSPI_DQ[3:2] (HOLD#, WP#).
// Single-line SPI, mode 0, SCK = clk / 4 (25 MHz at 100 MHz, 6.25 MHz at 25 MHz) through STARTUPE2.USRCCLKO (the configuration clock pin), DQ2 (WP#) and DQ3
// (HOLD#) held high.
// Three SCK cycles with CS# high come first (STARTUPE2 does not pass the first three after configuration, UG470).
//   rd_go: READ (03h) of 4 bytes at ADDR -> q (q[31:24] = the first byte). It takes about 300 clocks (8 bytes of 32 clocks, and gaps).
//   wr_go: WREN, SE (D8h, the 64 KB sector of ADDR), poll RDSR1 until WIP is 0, WREN, PP (02h) of the 4 bytes of d, poll again. It lasts as
//   long as the flash takes to erase the sector and program the page (the polls wait for it).
// `done` pulses at the end of either; `busy` is high from the request to `done`. A request while busy is ignored. ADDR must be outside the
// configuration bitstream (the default FF0000h is the last sector of 16 MB). An erased flash reads FFh, so q is FFFFFFFFh until a read.
// Status: in SIMILERA's board simulation both reads and writes run (the flash's contents stay in the project's board-state folder).
// On the real board neither has been verified yet; both samples' board builds therefore never write (their FLASH_WR parameter is 0).
module dm_qspi #(parameter [23:0] ADDR = 24'hFF0000) (
  input wire clk, input wire rd_go, input wire wr_go, input wire [31:0] d,
  output reg [31:0] q = 32'hFFFFFFFF, output reg busy = 1'b0, output reg done = 1'b0,
  output reg QSPI_CSN = 1'b1, inout wire [3:0] QSPI_DQ);
  reg sck = 1'b0, mosi = 1'b1;
  // DQ1 (data from the flash) is only read: it is left undriven, not assigned 1'bz (Yosys resolves a read of a bit that is always
  // assigned z to that constant; found in the netlist, 2026-12-11).
  assign QSPI_DQ[3:2] = 2'b11;
  assign QSPI_DQ[0] = mosi;
  STARTUPE2 #(.PROG_USR("FALSE"), .SIM_CCLK_FREQ(0.0)) startup_i (.CLK(1'b0), .GSR(1'b0), .GTS(1'b0), .KEYCLEARB(1'b1), .PACK(1'b0),
    .USRCCLKO(sck), .USRCCLKTS(1'b0), .USRDONEO(1'b1), .USRDONETS(1'b1));
  // one byte (or the three idle clocks): MOSI changes while SCK is low, MISO (DQ1) is read on the rising edge
  // q4 counts the four clocks of a bit: SCK rises after q4 = 1 and falls after q4 = 3 (two clocks high, two low); most significant bit first
  // txin is the byte the steps below hand over; only this block writes tx (one driver: tx was written by both blocks before 2026-12-11)
  reg [7:0] tx = 8'hFF, txin = 8'hFF, rx = 8'h00;
  reg [3:0] nb = 4'd0, nbits = 4'd8;
  reg [1:0] q4 = 2'd0;
  reg xgo = 1'b0, xbusy = 1'b0;
  always @(posedge clk) begin
    if (xgo) begin xbusy <= 1'b1; nb <= 4'd0; q4 <= 2'd0; tx <= txin; mosi <= txin[7]; end
    else if (xbusy) begin
      q4 <= q4 + 2'd1;
      if (q4 == 2'd1) begin sck <= 1'b1; rx <= {rx[6:0], QSPI_DQ[1] === 1'b1}; end
      if (q4 == 2'd3) begin
        sck <= 1'b0; nb <= nb + 4'd1;
        if (nb + 4'd1 == nbits) xbusy <= 1'b0; else begin mosi <= tx[6]; tx <= {tx[6:0], 1'b1}; end
      end
    end
  end
  // the steps: a small program per operation; each step is {kind, byte}: 0 CS low, 1 send, 2 receive into q, 3 CS high, 4 poll WIP (read
  // the status byte again, CS# still low, until WIP is 0; then CS# high; the step's byte is not used), 5 idle clocks, 7 end
  localparam [2:0] K_CSL = 0, K_TX = 1, K_RX = 2, K_CSH = 3, K_POLL = 4, K_PRE = 5, K_END = 7;
  reg [4:0] pc = 5'd0;
  reg wr = 1'b0, pre_done = 1'b0;
  reg [2:0] st = 3'd0;
  reg [3:0] gap = 4'd0;
  reg [10:0] step;
  // the two programs: wr = 0 the read (pc 0..9), wr = 1 the erase and program (pc 0..27)
  always @* begin
    if (!wr) case (pc)
      5'd0: step = {K_CSL, 8'h00}; 5'd1: step = {K_TX, 8'h03}; 5'd2: step = {K_TX, ADDR[23:16]}; 5'd3: step = {K_TX, ADDR[15:8]};
      5'd4: step = {K_TX, ADDR[7:0]}; 5'd5, 5'd6, 5'd7, 5'd8: step = {K_RX, 8'h00}; 5'd9: step = {K_CSH, 8'h00}; default: step = {K_END, 8'h00};
    endcase else case (pc)
      5'd0: step = {K_CSL, 8'h00}; 5'd1: step = {K_TX, 8'h06}; 5'd2: step = {K_CSH, 8'h00};
      5'd3: step = {K_CSL, 8'h00}; 5'd4: step = {K_TX, 8'hD8}; 5'd5: step = {K_TX, ADDR[23:16]}; 5'd6: step = {K_TX, ADDR[15:8]};
      5'd7: step = {K_TX, ADDR[7:0]}; 5'd8: step = {K_CSH, 8'h00};
      5'd9: step = {K_CSL, 8'h00}; 5'd10: step = {K_TX, 8'h05}; 5'd11: step = {K_POLL, 8'd3};
      5'd12: step = {K_CSL, 8'h00}; 5'd13: step = {K_TX, 8'h06}; 5'd14: step = {K_CSH, 8'h00};
      5'd15: step = {K_CSL, 8'h00}; 5'd16: step = {K_TX, 8'h02}; 5'd17: step = {K_TX, ADDR[23:16]}; 5'd18: step = {K_TX, ADDR[15:8]};
      5'd19: step = {K_TX, ADDR[7:0]}; 5'd20: step = {K_TX, d[31:24]}; 5'd21: step = {K_TX, d[23:16]}; 5'd22: step = {K_TX, d[15:8]};
      5'd23: step = {K_TX, d[7:0]}; 5'd24: step = {K_CSH, 8'h00};
      5'd25: step = {K_CSL, 8'h00}; 5'd26: step = {K_TX, 8'h05}; 5'd27: step = {K_POLL, 8'd3};
      default: step = {K_END, 8'h00};
    endcase
  end
  // st: 0 idle, 4 the three idle clocks (before the first operation only), 5 wait for them, 1 run the step at pc, 2 wait for a byte,
  // 3 the status poll. `gap` waits a few clocks after CS# changes (2 after CS# low, 8 with CS# high between commands).
  always @(posedge clk) begin
    xgo <= 1'b0; done <= 1'b0;
    if (gap != 4'd0) gap <= gap - 4'd1;
    else case (st)
      3'd0: if (rd_go || wr_go) begin busy <= 1'b1; wr <= wr_go; pc <= 5'd0; st <= pre_done ? 3'd1 : 3'd4; end
      3'd4: begin txin <= 8'hFF; nbits <= 4'd3; xgo <= 1'b1; pre_done <= 1'b1; st <= 3'd5; end   // the three idle clocks, CS# high
      3'd5: if (!xgo && !xbusy) begin nbits <= 4'd8; st <= 3'd1; end
      3'd1: case (step[10:8])
          K_CSL: begin QSPI_CSN <= 1'b0; pc <= pc + 5'd1; gap <= 4'd2; end
          K_CSH: begin QSPI_CSN <= 1'b1; pc <= pc + 5'd1; gap <= 4'd8; end
          K_TX, K_RX: begin txin <= (step[10:8] == K_TX) ? step[7:0] : 8'hFF; xgo <= 1'b1; st <= 3'd2; end
          K_POLL: begin txin <= 8'hFF; xgo <= 1'b1; st <= 3'd3; end
          default: begin QSPI_CSN <= 1'b1; busy <= 1'b0; done <= 1'b1; st <= 3'd0; end
        endcase
      3'd2: if (!xgo && !xbusy) begin if (step[10:8] == K_RX) q <= {q[23:0], rx}; pc <= pc + 5'd1; st <= 3'd1; end
      3'd3: if (!xgo && !xbusy) begin
          // RDSR1 is still selected: read the status again until WIP (bit 0) is 0, then deselect
          if (rx[0]) begin txin <= 8'hFF; xgo <= 1'b1; end
          else begin QSPI_CSN <= 1'b1; gap <= 4'd8; pc <= pc + 5'd1; st <= 3'd1; end
        end
      default: st <= 3'd0;
    endcase
  end
endmodule
