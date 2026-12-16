// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Board-simulation fixture (report 67 section 3.9): the Quad-SPI flash through STARTUPE2. A small program of SPI steps per MODE runs once
// and shows its result on LED[15:0]. SCK is CLK100MHZ / 4 (25 MHz), mode 0, given to STARTUPE2.USRCCLKO; SCK pauses low between steps
// (the flash has no minimum clock rate). Three SCK cycles with CS# high come first: STARTUPE2 does not pass the first three after
// configuration (UG470).
//   MODE 0: RDID (2 bytes), then RDSR1                         LED = 0120h
//   MODE 1: READ (03h) of 16 bytes at ADDR                       LED = the byte sum (0078h for 00h..0Fh)
//   MODE 2: WREN; PP of 16 bytes A5h at ADDR + 100h; poll WIP;
//           READ the 16 bytes back                               LED = 0A50h on erased flash
//   MODE 3: WREN; WRR SR1 = 00h, CR1 = 02h (QUAD); poll;
//           QOR (6Bh) of 16 bytes at ADDR                        LED = the byte sum
//   MODE 4: WREN; SE (D8h) at ADDR; poll; READ 16 bytes          LED = 0FF0h
//   MODE 5: as MODE 3's WRR, then QIOR (EBh) with mode byte A0h of 8 bytes at ADDR, a continuous read (no instruction) of 8 bytes at
//           ADDR + 8, then MBR (FFh for 8 clocks)                LED = the byte sum of the 16
module qspi_demo #(parameter integer MODE = 1, parameter [23:0] ADDR = 24'h400000)
  (input wire CLK100MHZ, output reg QSPI_CSN = 1'b1, inout wire [3:0] QSPI_DQ, output reg [15:0] LED = 16'h0000);
  // steps: {op, w, d}; w = lines (1, 2, 4), plus 8: do not add the bytes read to the sum
  localparam [3:0] S_END = 4'd0, S_CSL = 4'd1, S_CSH = 4'd2, S_TX = 4'd3, S_TXA = 4'd4, S_DUM = 4'd5, S_RX = 4'd6, S_BACK = 4'd7, S_TXN = 4'd8,
                   S_PRE = 4'd9, S_RES = 4'd10;
  reg [15:0] prog [0:63];
  integer n;
`define P(o, w, d) begin prog[n] = {o, w, d}; n = n + 1; end
  initial begin
    for (n = 0; n < 64; n = n + 1) prog[n] = 16'h0000;
    n = 0;
    `P(S_PRE, 4'd1, 8'h03)
    case (MODE)
      0: begin `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h9F) `P(S_RX, 4'd1, 8'h02) `P(S_CSH, 4'd1, 8'h00) `P(S_RES, 4'd1, 8'h00) `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h05) `P(S_RX, 4'd9, 8'h01) `P(S_CSH, 4'd1, 8'h00) end
      1: begin `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h03) `P(S_TXA, 4'd1, 8'h02) `P(S_TXA, 4'd1, 8'h01) `P(S_TXA, 4'd1, 8'h00) `P(S_RX, 4'd1, 8'h10) `P(S_CSH, 4'd1, 8'h00) `P(S_RES, 4'd1, 8'h01) end
      2: begin
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h06) `P(S_CSH, 4'd1, 8'h00)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h02) `P(S_TXA, 4'd1, 8'h06) `P(S_TXA, 4'd1, 8'h05) `P(S_TXA, 4'd1, 8'h04) `P(S_TXN, 4'd1, 8'h10) `P(S_CSH, 4'd1, 8'h00)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h05) `P(S_RX, 4'd9, 8'h01) `P(S_CSH, 4'd1, 8'h00) `P(S_BACK, 4'd1, 8'h04)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h03) `P(S_TXA, 4'd1, 8'h06) `P(S_TXA, 4'd1, 8'h05) `P(S_TXA, 4'd1, 8'h04) `P(S_RX, 4'd1, 8'h10) `P(S_CSH, 4'd1, 8'h00) `P(S_RES, 4'd1, 8'h01)
      end
      3, 5: begin
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h06) `P(S_CSH, 4'd1, 8'h00)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h01) `P(S_TX, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h02) `P(S_CSH, 4'd1, 8'h00)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h05) `P(S_RX, 4'd9, 8'h01) `P(S_CSH, 4'd1, 8'h00) `P(S_BACK, 4'd1, 8'h04)
        if (MODE == 3) begin
          `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h6B) `P(S_TXA, 4'd1, 8'h02) `P(S_TXA, 4'd1, 8'h01) `P(S_TXA, 4'd1, 8'h00) `P(S_DUM, 4'd4, 8'h08) `P(S_RX, 4'd4, 8'h10) `P(S_CSH, 4'd1, 8'h00) `P(S_RES, 4'd1, 8'h01)
        end else begin
          `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'hEB) `P(S_TXA, 4'd4, 8'h02) `P(S_TXA, 4'd4, 8'h01) `P(S_TXA, 4'd4, 8'h00) `P(S_TX, 4'd4, 8'hA0) `P(S_DUM, 4'd4, 8'h04) `P(S_RX, 4'd4, 8'h08) `P(S_CSH, 4'd1, 8'h00)
          `P(S_CSL, 4'd1, 8'h00) `P(S_TXA, 4'd4, 8'h0A) `P(S_TXA, 4'd4, 8'h09) `P(S_TXA, 4'd4, 8'h08) `P(S_TX, 4'd4, 8'hA0) `P(S_DUM, 4'd4, 8'h04) `P(S_RX, 4'd4, 8'h08) `P(S_CSH, 4'd1, 8'h00)
          `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd4, 8'hFF) `P(S_TX, 4'd4, 8'hFF) `P(S_TX, 4'd4, 8'hFF) `P(S_TX, 4'd4, 8'hFF) `P(S_CSH, 4'd1, 8'h00) `P(S_RES, 4'd1, 8'h01)
        end
      end
      4: begin
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h06) `P(S_CSH, 4'd1, 8'h00)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'hD8) `P(S_TXA, 4'd1, 8'h02) `P(S_TXA, 4'd1, 8'h01) `P(S_TXA, 4'd1, 8'h00) `P(S_CSH, 4'd1, 8'h00)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h05) `P(S_RX, 4'd9, 8'h01) `P(S_CSH, 4'd1, 8'h00) `P(S_BACK, 4'd1, 8'h04)
        `P(S_CSL, 4'd1, 8'h00) `P(S_TX, 4'd1, 8'h03) `P(S_TXA, 4'd1, 8'h02) `P(S_TXA, 4'd1, 8'h01) `P(S_TXA, 4'd1, 8'h00) `P(S_RX, 4'd1, 8'h10) `P(S_CSH, 4'd1, 8'h00) `P(S_RES, 4'd1, 8'h01)
      end
      default: ;
    endcase
    `P(S_END, 4'd1, 8'h00)
  end
`undef P

  // the address bytes: d[1:0] = byte (2: bits 23:16), d[2]: + 100h, d[3]: + 8
  function [7:0] abyte(input [7:0] d);
    reg [23:0] a;
    begin
      a = ADDR + (d[2] ? 24'h000100 : 24'h0) + (d[3] ? 24'h000008 : 24'h0);
      abyte = (d[1:0] == 2'd2) ? a[23:16] : (d[1:0] == 2'd1) ? a[15:8] : a[7:0];
    end
  endfunction

  reg [5:0] pc = 6'd0;
  reg busy = 1'b0, fin = 1'b0, done = 1'b0, sck = 1'b0;
  reg [1:0] q = 2'd0;
  reg [3:0] op = 4'd0, w = 4'd1, oe = 4'd0, ov = 4'd0;
  reg [7:0] sr = 8'd0, cnt = 8'd0, last = 8'd0, d = 8'd0;
  reg [3:0] nb = 4'd0;
  reg [15:0] sum = 16'd0, id = 16'd0, res = 16'd0;
  reg [2:0] gap = 3'd0;
  wire [3:0] lines = (w[2] ? 4'd4 : w[1] ? 4'd2 : 4'd1);
  wire [15:0] ins = prog[pc];
  genvar k;
  generate for (k = 0; k < 4; k = k + 1) begin : g_dq
    assign QSPI_DQ[k] = oe[k] ? ov[k] : 1'bz;
  end endgenerate

  STARTUPE2 #(.PROG_USR("FALSE"), .SIM_CCLK_FREQ(0.0)) startup_i (.CLK(1'b0), .GSR(1'b0), .GTS(1'b0), .KEYCLEARB(1'b1), .PACK(1'b0),
    .USRCCLKO(sck), .USRCCLKTS(1'b0), .USRDONEO(1'b1), .USRDONETS(1'b1));

  always @(posedge CLK100MHZ) begin
    if (gap != 3'd0) gap <= gap - 3'd1;
    else if (!busy && !done) begin
      op <= ins[15:12]; w <= ins[11:8]; d <= ins[7:0];
      case (ins[15:12])
        S_END: begin LED <= res; done <= 1'b1; end
        S_CSL: begin QSPI_CSN <= 1'b0; pc <= pc + 6'd1; gap <= 3'd2; end
        S_CSH: begin QSPI_CSN <= 1'b1; oe <= 4'b0000; pc <= pc + 6'd1; gap <= 3'd6; end
        S_RES: begin res <= ins[0] ? sum : id; pc <= pc + 6'd1; end
        S_BACK: pc <= last[0] ? pc - ins[5:0] : pc + 6'd1;
        default: begin
          // a step on the lines: bytes out (TX, TXA, TXN), cycles (DUM, PRE) or bytes in (RX)
          busy <= 1'b1; fin <= 1'b0; q <= 2'd0; nb <= 4'd0;
          sr <= (ins[15:12] == S_TXA) ? abyte(ins[7:0]) : (ins[15:12] == S_TXN) ? 8'hA5 : ins[7:0];
          cnt <= (ins[15:12] == S_TX || ins[15:12] == S_TXA) ? 8'd1 : ins[7:0];
        end
      endcase
    end else if (busy) begin
      q <= q + 2'd1;
      if (q == 2'd0) begin
        sck <= 1'b0;
        if (fin) begin busy <= 1'b0; pc <= pc + 6'd1; end
        else case (op)
          // x1 and x2: DQ2 (WP#) and DQ3 (HOLD#) held high; the lines the flash drives are released
          S_TX, S_TXA, S_TXN: begin
            oe <= (lines == 4) ? 4'b1111 : (lines == 2) ? 4'b1111 : 4'b1101;
            ov <= (lines == 4) ? sr[7:4] : (lines == 2) ? {2'b11, sr[7:6]} : {2'b11, 1'b0, sr[7]};
          end
          S_RX, S_DUM: oe <= (lines == 4) ? 4'b0000 : 4'b1100;
          default: oe <= 4'b0000;
        endcase
      end else if (q == 2'd2 && !fin) begin
        sck <= 1'b1;
        case (op)
          S_TX, S_TXA, S_TXN: begin
            sr <= (lines == 4) ? {sr[3:0], 4'b0} : (lines == 2) ? {sr[5:0], 2'b0} : {sr[6:0], 1'b0};
            if (nb + lines >= 4'd8) begin
              nb <= 4'd0;
              if (cnt == 8'd1) fin <= 1'b1;
              else begin cnt <= cnt - 8'd1; sr <= (op == S_TXN) ? 8'hA5 : sr; end
            end else nb <= nb + lines;
          end
          S_RX: begin : rx
            reg [7:0] b;
            b = (lines == 4) ? {sr[3:0], QSPI_DQ[3:0]} : (lines == 2) ? {sr[5:0], QSPI_DQ[1:0]} : {sr[6:0], QSPI_DQ[1]};
            sr <= b;
            if (nb + lines >= 4'd8) begin
              nb <= 4'd0; last <= b;
              if (!w[3]) begin sum <= sum + {8'd0, b}; id <= {id[7:0], b}; end
              if (cnt == 8'd1) fin <= 1'b1; else cnt <= cnt - 8'd1;
            end else nb <= nb + lines;
          end
          default: begin if (cnt == 8'd1) fin <= 1'b1; else cnt <= cnt - 8'd1; end
        endcase
      end
    end
  end
endmodule
