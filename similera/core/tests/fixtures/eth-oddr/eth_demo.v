// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Report 68 fixture eth-oddr: eth-demo with MODE 1 and ETH_REFCLK forwarded through ODDR from the 0-degree clock (TXD changes in the same
// time step as the REF_CLK edge: the model's note; the bytes are the same as eth-demo's).
// The eth-demo text follows. Report 68 fixture: the Nexys A7's Ethernet PHY over RMII. 50 MHz from MMCME2_BASE at 0 and 90 degrees; ETH_REFCLK is the 90-degree clock
// (or, with ODDR_CLK = 1, the 0-degree clock forwarded through ODDR); TX and RX run on the 0-degree clock; ETH_RSTN is held low for 100 us; an
// SMI master with MDC = 2.5 MHz. The board's MAC is 02:00:00:00:00:0A and its IP 192.168.1.10; the PC's are the defaults. A read that
// returns FFFFh (no PHY answer; on the board the first reads after the reset's release did so, 2026-12-09) is repeated, never taken as data.
// MODE 0: read PHY registers 2 and 3 (LED = the last value read). MODE 1: wait for the link, send one UDP frame "SIMILERA" to 192.168.1.1:5000
// (LED = 1 once sent). MODE 2: answer ARP for 192.168.1.10 and ICMP echo (LED = replies sent). MODE 3: UDP echo on port 5000 (LED = 1 once an
// echo is sent). MODE 4: wait for the link, ARP for 192.168.1.1, then ping it once (LED = replies received).
module eth_demo #(parameter integer MODE = 1, parameter integer ODDR_CLK = 1) (
  input wire CLK100MHZ, output wire ETH_REFCLK, output reg ETH_RSTN = 1'b0, output reg ETH_TXEN = 1'b0, output reg [1:0] ETH_TXD = 2'b00,
  input wire ETH_CRSDV, input wire ETH_RXERR, input wire [1:0] ETH_RXD, output reg ETH_MDC = 1'b0, inout wire ETH_MDIO, input wire ETH_INTN,
  output reg [15:0] LED = 16'd0);
  localparam [47:0] MYMAC = 48'h02000000000A, PCMAC = 48'h020000000001;
  localparam [31:0] MYIP = 32'hC0A8010A, PCIP = 32'hC0A80101;

  // ---- clocks
  wire fb, c0, c1, locked, clk50, clk50_90;
  MMCME2_BASE #(.CLKIN1_PERIOD(10.0), .CLKFBOUT_MULT_F(10.0), .CLKOUT0_DIVIDE_F(20.0), .CLKOUT1_DIVIDE(20), .CLKOUT1_PHASE(90.0)) mmcm
    (.CLKIN1(CLK100MHZ), .CLKFBIN(fb), .CLKFBOUT(fb), .CLKOUT0(c0), .CLKOUT1(c1), .LOCKED(locked), .PWRDWN(1'b0), .RST(1'b0));
  BUFG b0 (.I(c0), .O(clk50));
  BUFG b1 (.I(c1), .O(clk50_90));
  generate if (ODDR_CLK != 0) begin : g_oddr
    ODDR #(.DDR_CLK_EDGE("SAME_EDGE")) refclk_oddr (.Q(ETH_REFCLK), .C(clk50), .CE(1'b1), .D1(1'b1), .D2(1'b0), .R(1'b0), .S(1'b0));
  end else begin : g_mmcm
    assign ETH_REFCLK = clk50_90;
  end endgenerate

  // ---- the PHY's reset: low for 100 us (5000 cycles of 50 MHz, plus a margin); the first SMI frame 30 us after its release (on the board
  // the PHY did not answer a read at the release, 2026-12-09)
  reg [12:0] rc = 13'd0;
  reg smi_ok = 1'b0;
  always @(posedge clk50) if (locked) begin
    if (rc < 13'd6510) rc <= rc + 13'd1;
    if (rc >= 13'd5010) ETH_RSTN <= 1'b1;
    if (rc == 13'd6510) smi_ok <= 1'b1;
  end

  function [31:0] crc8(input [31:0] c, input [7:0] b);
    integer j;
    reg [31:0] x;
    begin x = c ^ {24'd0, b}; for (j = 0; j < 8; j = j + 1) x = x[0] ? ((x >> 1) ^ 32'hEDB88320) : (x >> 1); crc8 = x; end
  endfunction

  // ---- SMI master: MDC = clk50 / 20; MDIO changes after the falling edge, is sampled at the rising edge
  reg smi_go = 1'b0, smi_busy = 1'b0, smi_rd = 1'b1, smi_done = 1'b0, mdo = 1'b1, mdoe = 1'b0;
  reg [4:0] smi_reg = 5'd0;
  reg [15:0] smi_wd = 16'd0, smi_q = 16'd0;
  reg [63:0] sframe = 64'd0;
  reg [6:0] sbit = 7'd0;
  reg [4:0] mdiv = 5'd0;
  assign ETH_MDIO = mdoe ? mdo : 1'bz;
  always @(posedge clk50) begin
    smi_done <= 1'b0;
    if (smi_go && !smi_busy) begin
      smi_busy <= 1'b1; sbit <= 7'd0; mdiv <= 5'd0;
      sframe <= {32'hFFFFFFFF, 2'b01, smi_rd ? 2'b10 : 2'b01, 5'd1, smi_reg, smi_rd ? 2'b11 : 2'b10, smi_rd ? 16'hFFFF : smi_wd};
    end else if (smi_busy) begin
      mdiv <= (mdiv == 5'd19) ? 5'd0 : mdiv + 5'd1;
      if (mdiv == 5'd0) begin
        ETH_MDC <= 1'b0;
        if (sbit == 7'd64) begin smi_busy <= 1'b0; mdoe <= 1'b0; smi_done <= 1'b1; end
        else begin mdo <= sframe[63 - sbit]; mdoe <= !(smi_rd && sbit >= 7'd46); end
      end else if (mdiv == 5'd10) begin
        ETH_MDC <= 1'b1;
        if (smi_rd && sbit >= 7'd48) smi_q <= {smi_q[14:0], ETH_MDIO === 1'b0 ? 1'b0 : 1'b1};
        sbit <= sbit + 7'd1;
      end
    end
  end

  // ---- RMII transmit: preamble, txb[0 .. txlen-1], FCS
  reg [7:0] txb [0:127];
  reg [7:0] txlen = 8'd60;
  reg tx_go = 1'b0, tx_busy = 1'b0, tx_done = 1'b0;
  reg [7:0] ti = 8'd0;
  reg [1:0] tj = 2'd0;
  reg [1:0] tph = 2'd0;
  reg [31:0] tcrc = 32'd0, fcs = 32'd0;
  reg [7:0] tbt;
  always @(posedge clk50) begin
    tx_done <= 1'b0;
    if (tx_go && !tx_busy) begin tx_busy <= 1'b1; ti <= 8'd0; tj <= 2'd0; tph <= 2'd0; tcrc <= 32'hFFFFFFFF; end
    else if (tx_busy) begin
      if (tph == 2'd3) begin ETH_TXEN <= 1'b0; ETH_TXD <= 2'b00; tx_busy <= 1'b0; tx_done <= 1'b1; end
      else begin
        case (tph) 2'd0: tbt = (ti == 8'd7) ? 8'hD5 : 8'h55; 2'd1: tbt = txb[ti]; default: tbt = fcs[8 * ti +: 8]; endcase
        ETH_TXEN <= 1'b1; ETH_TXD <= {tbt[2 * tj + 1], tbt[2 * tj]};
        if (tj == 2'd3) begin
          tj <= 2'd0;
          if (tph == 2'd1) tcrc <= crc8(tcrc, tbt);
          if (tph == 2'd0 && ti == 8'd7) begin tph <= 2'd1; ti <= 8'd0; end
          else if (tph == 2'd1 && ti == txlen - 8'd1) begin tph <= 2'd2; ti <= 8'd0; fcs <= ~crc8(tcrc, tbt); end
          else if (tph == 2'd2 && ti == 8'd3) tph <= 2'd3;
          else ti <= ti + 8'd1;
        end else tj <= tj + 2'd1;
      end
    end
  end

  // ---- RMII receive: the bytes after the SFD into rxb; the FCS checked by the CRC residue. At the end of a frame the PHY may toggle CRS_DV
  // (low on a nibble's first di-bit, high on its second) while it still sends data, so a frame ends only when CRS_DV is low on two edges in a
  // row; the first low di-bit after the data is a partial byte and is not stored.
  reg [7:0] rxb [0:127];
  reg [1:0] rs = 2'd0, rj = 2'd0;
  reg [7:0] rcur = 8'd0;
  reg [10:0] rn = 11'd0, rx_len = 11'd0;
  reg [31:0] rcrc = 32'd0;
  reg rx_done = 1'b0, rx_ok = 1'b0, crs_p = 1'b0;
  always @(posedge clk50) begin
    rx_done <= 1'b0;
    crs_p <= (ETH_CRSDV === 1'b1);
    if (rs == 2'd2) begin
      if (ETH_CRSDV !== 1'b1 && !crs_p) begin rx_done <= 1'b1; rx_len <= rn; rx_ok <= (rcrc == 32'hDEBB20E3); rs <= 2'd0; end
      else begin
        rcur = {ETH_RXD, rcur[7:2]};
        if (rj == 2'd3) begin
          if (rn < 11'd128) rxb[rn] <= rcur;
          rn <= rn + 11'd1; rcrc <= crc8(rcrc, rcur); rj <= 2'd0;
        end else rj <= rj + 2'd1;
      end
    end else if (ETH_CRSDV !== 1'b1) rs <= 2'd0;
    else case (rs)
      2'd0: if (ETH_RXD == 2'b01) rs <= 2'd1;
      default: if (ETH_RXD == 2'b11) begin rs <= 2'd2; rj <= 2'd0; rn <= 11'd0; rcrc <= 32'hFFFFFFFF; end
    endcase
  end

  // ---- frames
  function [15:0] cks(input integer st, input integer len);
    integer j;
    reg [31:0] s;
    begin
      s = 32'd0;
      for (j = 0; j < len; j = j + 2) s = s + {txb[st + j], ((j + 1 < len) ? txb[st + j + 1] : 8'h00)};
      s = {16'd0, s[15:0]} + {16'd0, s[31:16]}; s = {16'd0, s[15:0]} + {16'd0, s[31:16]};
      cks = ~s[15:0];
    end
  endfunction
  integer k;
  reg [15:0] c16;
  reg [16:0] c17;
  task hdr(input [47:0] dst, input [15:0] ty);
    begin
      for (k = 0; k < 128; k = k + 1) txb[k] = 8'h00;
      {txb[0], txb[1], txb[2], txb[3], txb[4], txb[5]} = dst; {txb[6], txb[7], txb[8], txb[9], txb[10], txb[11]} = MYMAC; {txb[12], txb[13]} = ty;
    end
  endtask
  task iphdr(input [7:0] proto, input [15:0] tot, input [31:0] dst);
    begin
      txb[14] = 8'h45; {txb[16], txb[17]} = tot; {txb[18], txb[19]} = 16'h0001; txb[22] = 8'd64; txb[23] = proto;
      {txb[26], txb[27], txb[28], txb[29]} = MYIP; {txb[30], txb[31], txb[32], txb[33]} = dst;
      c16 = cks(14, 20); {txb[24], txb[25]} = c16;
    end
  endtask
  task swap_eth_ip;
    begin
      for (k = 0; k < 128; k = k + 1) txb[k] = rxb[k];
      for (k = 0; k < 6; k = k + 1) txb[k] = rxb[6 + k];
      {txb[6], txb[7], txb[8], txb[9], txb[10], txb[11]} = MYMAC;
      for (k = 0; k < 4; k = k + 1) begin txb[26 + k] = rxb[30 + k]; txb[30 + k] = rxb[26 + k]; end
    end
  endtask

  // ---- control
  reg [3:0] st = 4'd0;
  reg [15:0] cnt = 16'd0;
  reg [47:0] peer = 48'd0;
  wire is_arp_req = {rxb[12], rxb[13]} == 16'h0806 && {rxb[20], rxb[21]} == 16'h0001 && {rxb[38], rxb[39], rxb[40], rxb[41]} == MYIP;
  wire is_arp_rep = {rxb[12], rxb[13]} == 16'h0806 && {rxb[20], rxb[21]} == 16'h0002 && {rxb[28], rxb[29], rxb[30], rxb[31]} == PCIP;
  wire is_ip_me = {rxb[12], rxb[13]} == 16'h0800 && {rxb[30], rxb[31], rxb[32], rxb[33]} == MYIP;
  always @(posedge clk50) begin
    smi_go <= 1'b0; tx_go <= 1'b0;
    if (ETH_RSTN) case (MODE)
      0: case (st)
           4'd0: if (smi_ok) begin smi_rd <= 1'b1; smi_reg <= 5'd2; smi_go <= 1'b1; st <= 4'd1; end
           4'd1: if (smi_done) begin if (smi_q == 16'hFFFF) smi_go <= 1'b1; else begin LED <= smi_q; smi_reg <= 5'd3; smi_go <= 1'b1; st <= 4'd2; end end
           4'd2: if (smi_done) begin if (smi_q == 16'hFFFF) smi_go <= 1'b1; else begin LED <= smi_q; st <= 4'd3; end end
           default: ;
         endcase
      1, 4: case (st)
           4'd0: if (smi_ok) begin smi_rd <= 1'b1; smi_reg <= 5'd1; smi_go <= 1'b1; st <= 4'd1; end
           4'd1: if (smi_done) st <= (smi_q != 16'hFFFF && smi_q[2]) ? 4'd2 : 4'd0;
           4'd2: begin
             if (MODE == 1) begin
               hdr(PCMAC, 16'h0800); iphdr(8'd17, 16'd36, PCIP);
               {txb[34], txb[35]} = 16'd5000; {txb[36], txb[37]} = 16'd5000; {txb[38], txb[39]} = 16'd16;
               {txb[42], txb[43], txb[44], txb[45], txb[46], txb[47], txb[48], txb[49]} = "SIMILERA";
             end else begin
               hdr(48'hFFFFFFFFFFFF, 16'h0806);
               {txb[14], txb[15], txb[16], txb[17], txb[18], txb[19], txb[20], txb[21]} = 64'h0001080006040001;
               {txb[22], txb[23], txb[24], txb[25], txb[26], txb[27]} = MYMAC; {txb[28], txb[29], txb[30], txb[31]} = MYIP;
               {txb[38], txb[39], txb[40], txb[41]} = PCIP;
             end
             txlen <= 8'd60; tx_go <= 1'b1; st <= 4'd3;
           end
           4'd3: if (tx_done) begin if (MODE == 1) LED <= 16'd1; st <= 4'd4; end
           4'd4: if (MODE == 4 && rx_done && rx_ok && is_arp_rep) begin
             peer <= {rxb[22], rxb[23], rxb[24], rxb[25], rxb[26], rxb[27]}; LED <= 16'd1; st <= 4'd5;
           end
           4'd5: begin
             hdr(peer, 16'h0800); iphdr(8'd1, 16'd36, PCIP);
             txb[34] = 8'd8; {txb[38], txb[39]} = 16'h0001; {txb[40], txb[41]} = 16'h0001;
             {txb[42], txb[43], txb[44], txb[45], txb[46], txb[47], txb[48], txb[49]} = "SIMILERA";
             c16 = cks(34, 16); {txb[36], txb[37]} = c16;
             txlen <= 8'd60; tx_go <= 1'b1; st <= 4'd6;
           end
           4'd6: if (rx_done && rx_ok && is_ip_me && rxb[23] == 8'd1 && rxb[34] == 8'd0) begin LED <= 16'd2; st <= 4'd7; end
           default: ;
         endcase
      2, 3: case (st)
           4'd0: if (rx_done && rx_ok) begin
             if (MODE == 2 && is_arp_req) begin
               hdr({rxb[22], rxb[23], rxb[24], rxb[25], rxb[26], rxb[27]}, 16'h0806);
               {txb[14], txb[15], txb[16], txb[17], txb[18], txb[19], txb[20], txb[21]} = 64'h0001080006040002;
               {txb[22], txb[23], txb[24], txb[25], txb[26], txb[27]} = MYMAC; {txb[28], txb[29], txb[30], txb[31]} = MYIP;
               for (k = 0; k < 10; k = k + 1) txb[32 + k] = rxb[22 + k];
               txlen <= 8'd60; tx_go <= 1'b1; st <= 4'd1;
             end else if (MODE == 2 && is_ip_me && rxb[23] == 8'd1 && rxb[34] == 8'd8) begin
               swap_eth_ip; txb[34] = 8'd0;
               c17 = {1'b0, rxb[36], rxb[37]} + 17'h00800; c16 = c17[15:0] + {15'd0, c17[16]}; {txb[36], txb[37]} = c16;
               txlen <= rx_len[7:0] - 8'd4; tx_go <= 1'b1; st <= 4'd1;
             end else if (MODE == 3 && is_ip_me && rxb[23] == 8'd17 && {rxb[36], rxb[37]} == 16'd5000) begin
               swap_eth_ip; txb[34] = rxb[36]; txb[35] = rxb[37]; txb[36] = rxb[34]; txb[37] = rxb[35];
               txlen <= rx_len[7:0] - 8'd4; tx_go <= 1'b1; st <= 4'd1;
             end
           end
           4'd1: if (tx_done) begin cnt = cnt + 16'd1; LED <= (MODE == 3) ? 16'd1 : cnt; st <= 4'd0; end
           default: ;
         endcase
      default: ;
    endcase
  end
endmodule
