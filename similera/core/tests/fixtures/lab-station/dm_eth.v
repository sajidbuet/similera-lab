// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// dm_eth: the Nexys A7's Ethernet PHY over RMII (own code, for SIMILERA's demos and tests; built from eth-demo, report 68). Used unchanged
// by both samples (Logo breaker and Lab station).
// Pins: ETH_REFCLK (the PHY's 50 MHz reference clock, made here), ETH_RSTN (the PHY's reset, low-active), ETH_TXEN and ETH_TXD[1:0] (transmit),
// ETH_CRSDV and ETH_RXD[1:0] (receive), ETH_MDC and ETH_MDIO (SMI, the PHY's management bus). ETH_RXERR and ETH_INTN are not used.
// Clocks: 50 MHz from MMCME2_BASE (100 MHz x 10 = 1000 MHz inside the MMCM, divided by 20) at 0 and 90 degrees; ETH_REFCLK is the 90-degree
// clock (its edges come 5 ns after the MAC's), the MAC runs on the 0-degree clock (clk50). RMII moves two bits a clock (100 Mb/s): a byte
// takes four clk50 cycles, the least significant di-bit first.
// The PHY's reset is low for 100 us after the MMCM locks, the first SMI read 30 us after its release; register 1 of PHY address 1 is read
// (about every 125 us) until the link is up (bit 2). The link is not checked again after that. Then, all at once:
//   - ARP requests for MYIP are answered, ICMP echo requests (ping) too (a request frame of at most 132 bytes with its FCS: the receive
//     buffer keeps 128 bytes);
//   - a UDP frame to port 5006 is a command: its first data byte comes out on `cmd` (with `cmd_t` toggled, in the clk50 domain);
//   - each time `st_t` (from the top module's `clk` domain: 100 MHz in board simulation, 25 MHz on the board) toggles, one UDP frame from port 5005 to the PC's port 5005 carries "SIMILERA" and the 16 bytes
//     of `st_v` (most significant byte first; `st_v` must be stable from the toggle until the next one).
// `rx_n` / `tx_n` count the frames for this board and the frames sent; `cnt_t` toggles when they change (both in the clk50 domain). The
// `clk` side sees a toggle through two flip-flops and an edge check, then copies the value, which is stable by then.
// IPv4 headers are taken as 20 bytes (no options); the IP header checksum of a received frame and ETH_RXERR are not checked.
// `on` low holds the MMCM in reset: no clk50 and no ETH_REFCLK, so nothing here runs. If `on` is low from the start, the PHY stays in reset
// (ETH_RSTN starts low). If `on` goes low later, every clk50 register keeps its value (ETH_RSTN stays high, `link` stays set): the PHY is
// not reset again and the link is not read again when `on` returns. In SIMILERA's board simulation the PHY model at 50 MHz costs about three
// quarters of the run time (report 69 section 2.4), so the demos switch it on only when wanted.
// The board: 02:00:00:00:00:0A, 192.168.1.10; the PC: 02:00:00:00:00:01, 192.168.1.1 (the board simulator's virtual PC by default). The status
// frame goes to that fixed PC MAC address (no ARP lookup is made); the ARP and ping replies go to the asker's MAC address.
module dm_eth (
  input wire CLK100MHZ, output wire ETH_REFCLK, output reg ETH_RSTN = 1'b0, output reg ETH_TXEN = 1'b0, output reg [1:0] ETH_TXD = 2'b00,
  input wire ETH_CRSDV, input wire ETH_RXERR, input wire [1:0] ETH_RXD, output reg ETH_MDC = 1'b0, inout wire ETH_MDIO, input wire ETH_INTN,
  input wire on, input wire [127:0] st_v, input wire st_t,
  output reg [7:0] cmd = 8'h00, output reg cmd_t = 1'b0, output reg [7:0] rx_n = 8'd0, output reg [7:0] tx_n = 8'd0, output reg cnt_t = 1'b0,
  output reg link = 1'b0, output wire clk50_o);
  localparam [47:0] MYMAC = 48'h02000000000A, PCMAC = 48'h020000000001;
  localparam [31:0] MYIP = 32'hC0A8010A, PCIP = 32'hC0A80101;
  wire fb, c0, c1, locked, clk50, clk50_90;
  MMCME2_BASE #(.CLKIN1_PERIOD(10.0), .CLKFBOUT_MULT_F(10.0), .CLKOUT0_DIVIDE_F(20.0), .CLKOUT1_DIVIDE(20), .CLKOUT1_PHASE(90.0)) mmcm
    (.CLKIN1(CLK100MHZ), .CLKFBIN(fb), .CLKFBOUT(fb), .CLKOUT0(c0), .CLKOUT1(c1), .LOCKED(locked), .PWRDWN(1'b0), .RST(!on));
  BUFG b0 (.I(c0), .O(clk50));
  BUFG b1 (.I(c1), .O(clk50_90));
  assign ETH_REFCLK = clk50_90;
  assign clk50_o = clk50;
  // the PHY's reset: rc counts clk50 cycles (20 ns) once the MMCM is locked; ETH_RSTN rises at 5010 (100 us), SMI may start at 6510 (30 us later)
  reg [12:0] rc = 13'd0;
  reg smi_ok = 1'b0;
  always @(posedge clk50) if (locked) begin
    if (rc < 13'd6510) rc <= rc + 13'd1;
    if (rc >= 13'd5010) ETH_RSTN <= 1'b1;
    if (rc == 13'd6510) smi_ok <= 1'b1;
  end

  // Ethernet's CRC-32 (reflected polynomial EDB88320h), one byte at a time, least significant bit first
  function [31:0] crc8(input [31:0] c, input [7:0] b);
    integer j;
    reg [31:0] x;
    begin x = c ^ {24'd0, b}; for (j = 0; j < 8; j = j + 1) x = x[0] ? ((x >> 1) ^ 32'hEDB88320) : (x >> 1); crc8 = x; end
  endfunction

  // ---- SMI master (reads only): MDC = clk50 / 20 (2.5 MHz), a 64-bit frame takes 25.6 us. The frame: 32 preamble ones, start 01, read 10,
  // PHY address 1, register 1, turnaround (MDIO released), 16 data bits. MDIO is driven for the first 46 bits only and changes when MDC falls;
  // the data bits are read when MDC rises. An undriven MDIO reads as 1, so a PHY that does not answer gives FFFFh (not taken as link up).
  reg smi_go = 1'b0, smi_busy = 1'b0, smi_done = 1'b0, mdo = 1'b1, mdoe = 1'b0;
  reg [15:0] smi_q = 16'd0;
  reg [63:0] sframe = 64'd0;
  reg [6:0] sbit = 7'd0;
  reg [4:0] mdiv = 5'd0;
  assign ETH_MDIO = mdoe ? mdo : 1'bz;
  always @(posedge clk50) begin
    smi_done <= 1'b0;
    if (smi_go && !smi_busy) begin smi_busy <= 1'b1; sbit <= 7'd0; mdiv <= 5'd0; sframe <= {32'hFFFFFFFF, 4'b0110, 5'd1, 5'd1, 2'b11, 16'hFFFF}; end
    else if (smi_busy) begin
      mdiv <= (mdiv == 5'd19) ? 5'd0 : mdiv + 5'd1;
      if (mdiv == 5'd0) begin
        ETH_MDC <= 1'b0;
        if (sbit == 7'd64) begin smi_busy <= 1'b0; mdoe <= 1'b0; smi_done <= 1'b1; end
        else begin mdo <= sframe[63 - sbit]; mdoe <= (sbit < 7'd46); end
      end else if (mdiv == 5'd10) begin
        ETH_MDC <= 1'b1;
        if (sbit >= 7'd48) smi_q <= {smi_q[14:0], ETH_MDIO === 1'b0 ? 1'b0 : 1'b1};
        sbit <= sbit + 7'd1;
      end
    end
  end

  // ---- RMII transmit: preamble, txb[0 .. txlen-1], FCS
  // tph: 0 the preamble (seven 55h and the start delimiter D5h), 1 the frame's bytes, 2 the FCS (the inverted CRC, least significant byte
  // first), 3 the end: TXEN low, then the inter-frame gap (96 bit times = 48 clk50 cycles, `ig`) before `tx_done` and a new frame. Each
  // byte is four di-bits, one a clk50 cycle; tj picks the di-bit, ti the byte. txlen 60 is the shortest Ethernet frame without its FCS.
  reg [7:0] txb [0:127];
  reg [7:0] txlen = 8'd60;
  reg tx_go = 1'b0, tx_busy = 1'b0, tx_done = 1'b0;
  reg [7:0] ti = 8'd0;
  reg [1:0] tj = 2'd0, tph = 2'd0;
  reg [31:0] tcrc = 32'd0, fcs = 32'd0;
  reg [7:0] tbt;
  reg [5:0] ig = 6'd0;
  always @(posedge clk50) begin
    tx_done <= 1'b0;
    if (tx_go && !tx_busy) begin tx_busy <= 1'b1; ti <= 8'd0; tj <= 2'd0; tph <= 2'd0; tcrc <= 32'hFFFFFFFF; ig <= 6'd0; end
    else if (tx_busy) begin
      if (tph == 2'd3) begin
        ETH_TXEN <= 1'b0; ETH_TXD <= 2'b00;
        if (ig == 6'd47) begin tx_busy <= 1'b0; tx_done <= 1'b1; end else ig <= ig + 6'd1;
      end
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

  // ---- RMII receive (a frame ends when CRS_DV is low on two di-bits in a row, report 68)
  // rs: 0 wait for a preamble di-bit (01) with CRS_DV high, 1 wait for 11 (the last di-bit of the start delimiter D5h), 2 the frame: di-bits
  // are shifted into bytes (least significant first), the first 128 bytes are kept in rxb, every byte goes through the CRC. Near the end of a
  // frame CRS_DV may toggle on alternate di-bits while the data is still valid, so one low di-bit does not end the frame. A good frame,
  // FCS included, leaves the CRC register at DEBB20E3h (`rx_ok`).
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
        if (rj == 2'd3) begin if (rn < 11'd128) rxb[rn] <= rcur; rn <= rn + 11'd1; rcrc <= crc8(rcrc, rcur); rj <= 2'd0; end
        else rj <= rj + 2'd1;
      end
    end else if (ETH_CRSDV !== 1'b1) rs <= 2'd0;
    else case (rs)
      2'd0: if (ETH_RXD == 2'b01) rs <= 2'd1;
      default: if (ETH_RXD == 2'b11) begin rs <= 2'd2; rj <= 2'd0; rn <= 11'd0; rcrc <= 32'hFFFFFFFF; end
    endcase
  end

  // ---- frames
  // Byte offsets in a frame: 0..5 destination MAC, 6..11 source MAC, 12..13 EtherType (0806h ARP, 0800h IPv4).
  //   ARP: 20..21 operation (1 request, 2 reply), 22..27 sender MAC, 28..31 sender IP, 32..37 target MAC, 38..41 target IP.
  //   IPv4 (20-byte header from 14): 16..17 total length, 18..19 identification, 22 TTL, 23 protocol (1 ICMP, 17 UDP), 24..25 header
  //   checksum, 26..29 source IP, 30..33 destination IP; then from 34 ICMP (34 type, 36..37 checksum) or UDP (34..35 source port, 36..37
  //   destination port, 38..39 length, 40..41 checksum, data from 42).
  // cks: the IP header checksum, the inverted one's-complement sum of the 16-bit words of txb[s0 .. s0 + len - 1].
  function [15:0] cks(input integer s0, input integer len);
    integer j;
    reg [31:0] s;
    begin
      s = 32'd0;
      for (j = 0; j < len; j = j + 2) s = s + {txb[s0 + j], ((j + 1 < len) ? txb[s0 + j + 1] : 8'h00)};
      s = {16'd0, s[15:0]} + {16'd0, s[31:16]}; s = {16'd0, s[15:0]} + {16'd0, s[31:16]};
      cks = ~s[15:0];
    end
  endfunction
  integer k;
  reg [15:0] c16;
  reg [16:0] c17;
  // The tasks and the control block write txb with blocking assignments: a whole reply frame is built in one clk50 cycle (simple to read;
  // it costs logic, not time). hdr: clear txb, then the Ethernet header (destination, MYMAC, EtherType).
  task hdr(input [47:0] dst, input [15:0] ty);
    begin
      for (k = 0; k < 128; k = k + 1) txb[k] = 8'h00;
      {txb[0], txb[1], txb[2], txb[3], txb[4], txb[5]} = dst; {txb[6], txb[7], txb[8], txb[9], txb[10], txb[11]} = MYMAC; {txb[12], txb[13]} = ty;
    end
  endtask
  // swap_eth_ip: the received frame, sent back: the asker's MAC becomes the destination, MYMAC the source, the two IP addresses change
  // places (the IP header checksum stays valid: swapping two words does not change the sum).
  task swap_eth_ip;
    begin
      for (k = 0; k < 128; k = k + 1) txb[k] = rxb[k];
      for (k = 0; k < 6; k = k + 1) txb[k] = rxb[6 + k];
      {txb[6], txb[7], txb[8], txb[9], txb[10], txb[11]} = MYMAC;
      for (k = 0; k < 4; k = k + 1) begin txb[26 + k] = rxb[30 + k]; txb[30 + k] = rxb[26 + k]; end
    end
  endtask

  // ---- control
  // sst: 0 wait `w` clocks, then start an SMI read of register 1; 1 the read is back: link up (bit 2) goes on to 2, else wait 5000 clocks
  // (100 us) and read again; 2 serve: a received good frame first, else a pending status frame; 3 wait until the frame is sent.
  // spend: a status frame is wanted (st_t toggled while the link is up); rxp: a good frame waits in rxb (rxl bytes, FCS included).
  reg [2:0] sst = 3'd0;
  reg [15:0] w = 16'd0;
  reg [2:0] tsync = 3'b000;
  reg spend = 1'b0, rxp = 1'b0;
  reg [10:0] rxl = 11'd0;
  wire is_arp_req = {rxb[12], rxb[13]} == 16'h0806 && {rxb[20], rxb[21]} == 16'h0001 && {rxb[38], rxb[39], rxb[40], rxb[41]} == MYIP;
  wire is_ip_me = {rxb[12], rxb[13]} == 16'h0800 && {rxb[30], rxb[31], rxb[32], rxb[33]} == MYIP;
  always @(posedge clk50) begin
    smi_go <= 1'b0; tx_go <= 1'b0;
    tsync <= {tsync[1:0], st_t};
    if (tsync[2] != tsync[1] && link) spend <= 1'b1;
    if (rx_done && rx_ok) begin rxp <= 1'b1; rxl <= rx_len; end
    if (ETH_RSTN) case (sst)
      3'd0: if (smi_ok && !smi_busy) begin if (w == 16'd0) begin smi_go <= 1'b1; sst <= 3'd1; end else w <= w - 16'd1; end
      3'd1: if (smi_done) begin if (smi_q != 16'hFFFF && smi_q[2]) begin link <= 1'b1; sst <= 3'd2; end else begin w <= 16'd5000; sst <= 3'd0; end end
      3'd2: if (rxp && !(rx_done && rx_ok)) begin             // (not in the clock where a newer frame lands in rxb)
          rxp <= 1'b0;
          // an ARP request for MYIP: reply with MYMAC (operation 2), the asker's MAC and IP as the target
          if (is_arp_req) begin
            rx_n <= rx_n + 8'd1; cnt_t <= ~cnt_t;
            hdr({rxb[22], rxb[23], rxb[24], rxb[25], rxb[26], rxb[27]}, 16'h0806);
            {txb[14], txb[15], txb[16], txb[17], txb[18], txb[19], txb[20], txb[21]} = 64'h0001080006040002;
            {txb[22], txb[23], txb[24], txb[25], txb[26], txb[27]} = MYMAC; {txb[28], txb[29], txb[30], txb[31]} = MYIP;
            for (k = 0; k < 10; k = k + 1) txb[32 + k] = rxb[22 + k];
            txlen <= 8'd60; tx_go <= 1'b1; sst <= 3'd3;
          // ping: an ICMP echo request (type 8) to MYIP becomes an echo reply (type 0). Type 8 -> 0 lowers the sum by 0800h, so the ICMP
          // checksum is raised by 0800h (one's complement, end-around carry). The reply is the request's length without its FCS.
          end else if (is_ip_me && rxb[23] == 8'd1 && rxb[34] == 8'd8 && rxl <= 11'd132) begin
            rx_n <= rx_n + 8'd1; cnt_t <= ~cnt_t;
            swap_eth_ip; txb[34] = 8'd0;
            c17 = {1'b0, rxb[36], rxb[37]} + 17'h00800; c16 = c17[15:0] + {15'd0, c17[16]}; {txb[36], txb[37]} = c16;
            txlen <= rxl[7:0] - 8'd4; tx_go <= 1'b1; sst <= 3'd3;
          // a UDP frame to port 5006: its first data byte is the command (no reply)
          end else if (is_ip_me && rxb[23] == 8'd17 && {rxb[36], rxb[37]} == 16'd5006) begin
            rx_n <= rx_n + 8'd1; cnt_t <= ~cnt_t; cmd <= rxb[42]; cmd_t <= ~cmd_t;
          end
        end else if (spend) begin
          // the status frame: IPv4 total length 52 (20 + 8 + 24), identification = tx_n, TTL 64, UDP; UDP length 32 (8 + 24), UDP checksum 0
          // (none); data "SIMILERA" and the 16 bytes of st_v. 66 bytes before the FCS.
          spend <= 1'b0;
          hdr(PCMAC, 16'h0800);
          txb[14] = 8'h45; {txb[16], txb[17]} = 16'd52; {txb[18], txb[19]} = {8'd0, tx_n}; txb[22] = 8'd64; txb[23] = 8'd17;
          {txb[26], txb[27], txb[28], txb[29]} = MYIP; {txb[30], txb[31], txb[32], txb[33]} = PCIP;
          c16 = cks(14, 20); {txb[24], txb[25]} = c16;
          {txb[34], txb[35]} = 16'd5005; {txb[36], txb[37]} = 16'd5005; {txb[38], txb[39]} = 16'd32;
          {txb[42], txb[43], txb[44], txb[45], txb[46], txb[47], txb[48], txb[49]} = "SIMILERA";
          for (k = 0; k < 16; k = k + 1) txb[50 + k] = st_v[127 - 8 * k -: 8];
          txlen <= 8'd66; tx_go <= 1'b1; sst <= 3'd3;
        end
      3'd3: if (tx_done) begin tx_n <= tx_n + 8'd1; cnt_t <= ~cnt_t; sst <= 3'd2; end
      default: sst <= 3'd0;
    endcase
  end
endmodule
