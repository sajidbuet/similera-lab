// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Lab station (report 69, candidate B): an instrument dashboard at 640x480 that uses every part of the Nexys A7-100T at once. Own code, written
// for SIMILERA's demos and tests; dm_sdfat, dm_qspi, dm_eth and dm_io are the same blocks as in SIMILERA's Logo breaker sample, dm_pdm with a
// sign output added. The two logo pictures on the card (sdcard/SIMILERA.BMP, SAJIDLAB.BMP) are the author's artwork under CC BY-NC-ND 4.0
// (see LICENSE-ARTWORK.txt); they are not covered by the code's licence.
//
// Files: lab_station.v (this top module: video, text, tiles, LEDs, 7-segment, serial line), dm_io.v (sensors, XADC, microphone, PS/2,
// serial transmitter, 7-segment scan), dm_sdfat.v (microSD card), dm_qspi.v (flash), dm_eth.v (Ethernet), lab_station.xdc (pins).
// Clock: everything runs on `clk` except the Ethernet MAC's 50 MHz, made inside dm_eth. On the board (SIM = 0) `clk` is 25 MHz from an MMCM
// (CLK100MHZ x 10 / 40), which is also the VGA pixel clock: a pixel a clock, 59.5 frames a second, and one clock of 40 ns for the logic
// (the open tools could not close the samples at 100 MHz, 2026-12-11). In board simulation (SIM = 1) `clk` is CLK100MHZ itself, as before.
// CLK_HZ is `clk`'s rate; the buses' and the serial line's dividers are computed from it. Slower rates (frames, the buses' clocks) come from
// counters and one-clock enable pulses, not from extra clocks.
//
// Video: a 640x480 layout. SIM = 1 (default when SIMILERA's board simulator compiles the design, which defines SIMILERA_BOARD_SIM): the
// layout at half size in SIMILERA's 320x240 simulation mode (a pixel every clock, 360 x 250 = 90 000 clocks a frame). SIM = 0: the board's
// 640x480 at 60 Hz (a pixel a clock at 25 MHz). A "demo second" is 15 frames in SIM = 1 (Board Simulation shows at most 15 frames a second),
// 60 frames in SIM = 0.
//
// The screen: a title bar (the logo from the card, 320x128, and the station's status), then six tiles:
//   1 temperature (ADT7420) with a trend of the last 52 demo seconds   2 tilt (ADXL362): a bubble level and x/y/z bars
//   3 microphone: level history (one point a frame) and the frequency (zero crossings in 10 ms)   4 XADC VAUX3 trace and the die temperature
//   5 Ethernet: link, frame counters, the last command   6 switches, buttons, Pmod JD, the last key, serial lines
//
//   BTNL/BTNR/BTNU/BTND  select a tile (yellow border; its value on the 7-segment)   BTNC  hold the traces (press again to release)
//   CPU RESET  clear the traces and the tare, release the hold (when the button is released)
//   PS/2 keys: T tare the tilt, two digits set the alarm, S save the alarm and the tare in the flash (only with FLASH_WR = 1), L load the other
//   logo (once the card is idle and its file system was read)
//   SW1  alarm sound   SW4  microphone on   SW13  Ethernet on (both cost simulation speed; ETH_SW = 0 / MIC_SW = 0 keep them on)
//   LD7..0 microphone level, LD8 link, LD9 alarm, LD10 hold, LD11 logo read, LD12 off, LD15..13 the selected tile (1..6, binary)
//   RGB LED 1 (LED16): red alarm (temperature >= the alarm), green ok, blue added while holding.  RGB LED 2 (LED17): the tilt as a colour (PWM)
//   Serial line (115 200 baud, 8N1, transmit only): one CSV line a demo second
//   "LS,F<frame>,X<x>,Y<y>,Z<z>,T<temp>,V<xadc code>,M<mic>,Q<freq Hz>,A<alarm>". UART_TXD_IN (the PC's transmit line) is not used.
//   Ethernet: ARP and ping for 192.168.1.10; one UDP status frame a demo second to 192.168.1.1:5005; a UDP byte to port 5006: '1'..'6' select
//   a tile, 'H' toggles hold.   Quad-SPI flash at FF0000h: the calibration (A5h, alarm, tare x, tare y), read at the start.
//   microSD (FAT16): SIMILERA.BMP or SAJIDLAB.BMP, then CONFIG.TXT (e.g. "ALARM=30": the first one or two digits after an "=" set the alarm;
//   the name before the "=" is not checked. The file is not used if the flash holds a calibration or the alarm was typed before it was read).
//   JA1 demo-second toggle, JA2 link, JA3 hold, JA4 alarm.   JD1..4 shown in tile 6.   Audio: a 1 kHz tone while the alarm is on, with SW1.
//
// Parameters:
//   SIM       1: SIMILERA's 320x240 simulation video mode, the layout at half size (dm_video.v); 0: the board's 640x480 at 60 Hz. Default 1
//             when SIMILERA_BOARD_SIM is defined (the board simulator), else 0 (synthesis for the board, and Run Simulation unless the
//             testbench sets it).
//   ETH_SW    1 (default): the Ethernet runs only while SW13 is on; 0: always on.
//   MIC_SW    1 (default): the microphone runs only while SW4 is on; 0: always on. (Each costs board-simulation speed.)
//   XADC_EXT  1: the XADC reads VAUX3 (JXADC1/JXADC7); 0: VAUX3 is tied to 0, because the open place-and-route cannot route the XADC's analog
//             pins yet. On the board build tile 4's VAUX3 trace and value therefore read 0; the die temperature still works. Default 1
//             under SIMILERA_BOARD_SIM, else 0.
//   FLASH_WR  1: the S key writes the calibration to the flash; 0: S does nothing, because flash read and write on the real board are not yet
//             verified (the calibration is still read at start-up). Default 1 under SIMILERA_BOARD_SIM, else 0.
`ifdef SIMILERA_BOARD_SIM
`define LAB_STATION_SIM 1
`else
`define LAB_STATION_SIM 0
`endif
module lab_station #(parameter integer SIM = `LAB_STATION_SIM, parameter integer ETH_SW = 1, parameter integer MIC_SW = 1,
                     parameter integer XADC_EXT = `LAB_STATION_SIM, parameter integer FLASH_WR = `LAB_STATION_SIM) (
  // The port names are the board's pin names; lab_station.xdc puts each port on its pin.
  input  wire        CLK100MHZ,
  input  wire        CPU_RESETN,
  input  wire [15:0] SW,
  input  wire        BTNC, BTNU, BTND, BTNL, BTNR,
  output reg  [15:0] LED = 16'd0,
  output wire        LED16_R, LED16_G, LED16_B, LED17_R, LED17_G, LED17_B,
  output wire        CA, CB, CC, CD, CE, CF, CG, DP,
  output wire [7:0]  AN,
  output reg  [3:0]  VGA_R = 4'd0,                    // one declaration per initialised port: Yosys refuses several in one line
  output reg  [3:0]  VGA_G = 4'd0,
  output reg  [3:0]  VGA_B = 4'd0,
  output reg         VGA_HS = 1'b1,
  output reg         VGA_VS = 1'b1,
  output wire        UART_RXD_OUT,
  input  wire        UART_TXD_IN,
  inout  wire        PS2_CLK, PS2_DATA,
  output wire        TMP_SCL,
  inout  wire        TMP_SDA,
  output wire        ACL_SCLK, ACL_MOSI, ACL_CSN,
  input  wire        ACL_MISO,
  output wire        M_CLK, M_LRSEL,
  input  wire        M_DATA,
  output wire        AUD_PWM, AUD_SD,
  output wire        SD_RESET, SD_SCK, SD_CMD,
  inout  wire [3:0]  SD_DAT,
  output wire        QSPI_CSN,
  inout  wire [3:0]  QSPI_DQ,
  output wire        ETH_REFCLK, ETH_RSTN, ETH_TXEN, ETH_MDC,
  output wire [1:0]  ETH_TXD,
  input  wire        ETH_CRSDV, ETH_RXERR, ETH_INTN,
  input  wire [1:0]  ETH_RXD,
  inout  wire        ETH_MDIO,
  output wire [3:0]  JA,                               // JA1..JA4 (SIMILERA reads a vector as [n-1:0]: JA[0] is the pin JA1)
  input  wire [3:0]  JD,                               // JD1..JD4
  input  wire        XA1_P, XA1_N                      // JXADC1 / JXADC7: VAUX3
);
  localparam integer CLK_HZ = SIM ? 100000000 : 25000000;
  wire clk;
  generate if (SIM != 0) begin : g_clk
    assign clk = CLK100MHZ;
  end else begin : g_clk
    // 100 MHz x 10 = 1000 MHz inside the MMCM (its allowed range is 600..1200 MHz), divided by 40: 25 MHz
    wire cfb, c25, lk;
    MMCME2_BASE #(.CLKIN1_PERIOD(10.0), .CLKFBOUT_MULT_F(10.0), .CLKOUT0_DIVIDE_F(40.0)) mmcm
      (.CLKIN1(CLK100MHZ), .CLKFBIN(cfb), .CLKFBOUT(cfb), .CLKOUT0(c25), .LOCKED(lk), .PWRDWN(1'b0), .RST(1'b0));
    BUFG bg (.I(c25), .O(clk));
  end endgenerate
  localparam integer DSEC = SIM ? 15 : 60;             // frames in a demo second

  // ================================================================================================================ video timing
  // SIM = 1: SIMILERA's 320x240 simulation mode, 360 x 250 = 90 000 clocks a frame at a pixel a clock (report 74: the 640x480 picture took
  // 333 200 clocks a frame, too many for 15 frames a second). The picture below is drawn for 640x480 and, with SIM = 1, sees every second
  // pixel of every second line (px, py): the same layout at half size, the font one pixel per font pixel (Board Simulation's zoom of 2 shows
  // it as the board does). SIM = 0: 800 x 525 at 25 MHz (a pixel a clock of `clk`) = 59.5 frames a second (the 640x480 standard's pixel
  // clock is 25.175 MHz). VGA_R/G/B are 4 bits each; the sync pulses are low-active.
  // The timing is dm_video's (dm_video.v), with the layout 640 wide: (px, py) is the pixel of the 640x480 layout.
  localparam [3:0] RYS = SIM ? 4'd2 : 4'd1;          // the step of ry a line (a text row is 12 lines of the 640x480 layout)
  wire en = 1'b1;                                      // the pixel enable: every clock in both modes (kept as a name for the logic below)
  wire [9:0] px, py;
  wire ftick, vis0, hs0, vs0, eol, eof;                // once a frame after the visible part; a visible pixel; the sync lines; line, frame end
  dm_video #(.SIM(SIM), .LW(640)) video (.clk(clk), .hc(), .vc(), .x(px), .y(py), .yn(), .vis(vis0), .ftick(ftick), .eol(eol), .eof(eof),
                                         .hs_n(hs0), .vs_n(vs0));
  reg [5:0] cy = 6'd0;                                 // text row (12 lines each) and the line in it
  reg [3:0] ry = 4'd0;                                 // (counted along with the lines, so no division by 12 is needed)
  always @(posedge clk) begin
    if (eof) begin cy <= 6'd0; ry <= 4'd0; end
    else if (eol) begin if (ry == 4'd12 - RYS) begin ry <= 4'd0; cy <= cy + 6'd1; end else ry <= ry + RYS; end
  end

  // ================================================================================================================ demo seconds, inputs
  // `dsec` pulses for one clock every DSEC frames; `dsq` toggles with it (JA1); frame_n and dsec_n count frames and demo seconds
  reg [15:0] frame_n = 16'd0, dsec_n = 16'd0;
  reg [6:0] fsec = 7'd0;
  reg dsec = 1'b0, dsq = 1'b0;
  always @(posedge clk) begin
    dsec <= 1'b0;
    if (ftick) begin
      frame_n <= frame_n + 16'd1;
      if (fsec == DSEC - 1) begin fsec <= 7'd0; dsec <= 1'b1; dsq <= ~dsq; dsec_n <= dsec_n + 16'd1; end else fsec <= fsec + 7'd1;
    end
  end
  // CPU_RESETN through three flip-flops. It is not a reset of the logic: every register starts from its initial value (set when the FPGA
  // is configured); releasing the button only clears the traces, the tare and the hold.
  reg [2:0] rsync = 3'b111;
  always @(posedge clk) rsync <= {rsync[1:0], CPU_RESETN};
  wire rst_rel = !rsync[2] && rsync[1];                // CPU RESET released

  // sensors: the tilt each frame, the temperature each demo second (and once at the start)
  // ax, ay, az: acceleration in 1/64 g (signed); traw: the ADT7420's register (1/16 degree C in bits 15..3); tok: the sensor answered
  wire signed [7:0] ax, ay, az;
  wire [15:0] traw;
  wire tok, acc_n, tmp_n;
  reg first_t = 1'b1;
  always @(posedge clk) if (ftick) first_t <= 1'b0;
  // SCLK 1 MHz (SPI_DIV clocks a half period), SCL 100 kHz (I2C_DIV clocks a quarter period) at either clock rate
  dm_sensors #(.SPI_DIV(CLK_HZ / 2000000), .I2C_DIV(CLK_HZ / 400000)) sensors (.clk(clk), .poll_acc(ftick), .poll_tmp(dsec || (ftick && first_t)), .ACL_SCLK(ACL_SCLK), .ACL_MOSI(ACL_MOSI), .ACL_CSN(ACL_CSN),
    .ACL_MISO(ACL_MISO), .TMP_SCL(TMP_SCL), .TMP_SDA(TMP_SDA), .ax(ax), .ay(ay), .az(az), .traw(traw), .tok(tok), .acc_n(acc_n), .tmp_n(tmp_n));
  // the XADC: xt the die temperature code, xv3 the VAUX3 code (0..4095 for 0..1 V); XADC_EXT = 0 ties VAUX3 to 0 (see the parameters)
  wire [11:0] xt, xv3;
  dm_xadc xadc (.clk(clk), .vp3(XADC_EXT != 0 ? XA1_P : 1'b0), .vn3(XADC_EXT != 0 ? XA1_N : 1'b0), .t_code(xt), .v3(xv3));
  // the microphone: level 0..64 (new each frame) and the sign of the sound (mpos); off while SW4 is off when MIC_SW = 1
  wire [6:0] mic;
  wire mpos;
  // M_CLK 2 MHz (2.08 MHz at 25 MHz)
  dm_pdm #(.MIC_DIV(CLK_HZ / 4000000)) pdm (.clk(clk), .on((MIC_SW == 0) || SW[4]), .frame(ftick), .M_CLK(M_CLK), .M_DATA(M_DATA), .M_LRSEL(M_LRSEL), .level(mic), .pos(mpos));
  // the PS/2 keyboard: kvalid pulses with each scan code (set 2), kmake high for a press, low for a release
  wire [7:0] kcode;
  wire kvalid, kmake;
  // (a 200 us gap starts a new word)
  dm_ps2rx #(.GAP(CLK_HZ / 5000)) ps2 (.clk(clk), .PS2_CLK(PS2_CLK), .PS2_DATA(PS2_DATA), .code(kcode), .valid(kvalid), .make(kmake));

  // the microphone's frequency: sign changes of the PDM windows (15.6 k a second) in 10 ms; Hz = changes * 50
  // (a period has two sign changes, and 10 ms is 1/100 s). fw counts the CLK_HZ / 100 clocks of 10 ms of simulated or real time; zc_last
  // holds the count of the last 10 ms. With 15 625 windows a second the highest frequency it can count is about 7.8 kHz.
  reg [19:0] fw = 20'd0;
  reg [11:0] zc = 12'd0, zc_last = 12'd0;
  reg mpos_q = 1'b0;
  always @(posedge clk) begin
    mpos_q <= mpos;
    if (fw == CLK_HZ / 100 - 1) begin fw <= 20'd0; zc_last <= zc; zc <= {11'd0, mpos != mpos_q}; end
    else begin fw <= fw + 20'd1; if (mpos != mpos_q) zc <= zc + 12'd1; end
  end
  wire [17:0] freq = zc_last * 6'd50;

  // ================================================================================================================ station state
  reg [2:0] sel_t = 3'd0;                              // selected tile 0..5 (shown as 1..6): 0 1 2 the top row, 3 4 5 the bottom row
  reg hold = 1'b0;                                     // the traces stop moving
  reg [6:0] alarm = 7'd30;                             // degrees C
  localparam integer NDEC = 18;                        // the values dm_dec turns into decimal digits (listed at its instance, below)
  wire [24*NDEC-1:0] dec;
  reg signed [7:0] tare_x = 8'sd0, tare_y = 8'sd0;     // the tilt taken as level (subtracted from x and y)
  reg [7:0] klast = 8'h00, lcmd = 8'h00;               // the last key's scan code, the last network command
  reg al_user = 1'b0;                                 // the alarm was typed (CONFIG.TXT no longer sets it)
  reg [4:0] bprev = 5'd0;                              // the buttons one frame ago {U, D, L, R, C}: a press is "now 1, before 0"
  wire signed [7:0] axt = ax - tare_x, ayt = ay - tare_y;
  function [4:0] kdig(input [7:0] c);                  // a digit key's value (scan code set 2), 31 for another key
    case (c)
      8'h45: kdig = 5'd0; 8'h16: kdig = 5'd1; 8'h1E: kdig = 5'd2; 8'h26: kdig = 5'd3; 8'h25: kdig = 5'd4;
      8'h2E: kdig = 5'd5; 8'h36: kdig = 5'd6; 8'h3D: kdig = 5'd7; 8'h3E: kdig = 5'd8; 8'h46: kdig = 5'd9; default: kdig = 5'd31;
    endcase
  endfunction
  // the flash: read the calibration once; save it on S
  // dm_qspi at FF0000h: A5h, the alarm (0..99), tare x, tare y. fl: F_READ reading, F_OK a calibration was found and used, F_NONE none
  // (an erased flash reads FFh), F_SAVING / F_SAVED the S key's write (FLASH_WR = 1 only).
  localparam [2:0] F_READ = 0, F_OK = 1, F_NONE = 2, F_SAVING = 3, F_SAVED = 4;
  reg [2:0] fl = F_READ;
  reg q_rd = 1'b0, q_wr = 1'b0, q_init = 1'b0;
  wire [31:0] q_q;
  wire q_busy, q_done;
  dm_qspi #(.ADDR(24'hFF0000)) qspi (.clk(clk), .rd_go(q_rd), .wr_go(q_wr), .d({8'hA5, 1'b0, alarm, tare_x, tare_y}), .q(q_q), .busy(q_busy),
    .done(q_done), .QSPI_CSN(QSPI_CSN), .QSPI_DQ(QSPI_DQ));
  // Ethernet (SW13 off holds its MMCM in reset: no 50 MHz clock). Off from the start, the PHY stays in reset; switched off later, the
  // Ethernet just stops (the PHY is not reset again and `link` keeps its value, see dm_eth).
  reg [127:0] st_v = 128'd0;
  reg st_t = 1'b0;
  wire eth_on = (ETH_SW == 0) || SW[13];
  wire [7:0] ecmd, erx, etx;
  wire ecmd_t, ecnt_t, elink, clk50;
  dm_eth eth (.CLK100MHZ(CLK100MHZ), .ETH_REFCLK(ETH_REFCLK), .ETH_RSTN(ETH_RSTN), .ETH_TXEN(ETH_TXEN), .ETH_TXD(ETH_TXD), .ETH_CRSDV(ETH_CRSDV),
    .ETH_RXERR(ETH_RXERR), .ETH_RXD(ETH_RXD), .ETH_MDC(ETH_MDC), .ETH_MDIO(ETH_MDIO), .ETH_INTN(ETH_INTN), .on(eth_on), .st_v(st_v), .st_t(st_t),
    .cmd(ecmd), .cmd_t(ecmd_t), .rx_n(erx), .tx_n(etx), .cnt_t(ecnt_t), .link(elink), .clk50_o(clk50));
  // From the 50 MHz domain: the toggles and `link` through three flip-flops; a change of `ecnt_t` copies the counters (stable by then)
  reg [2:0] cts = 3'b000, nts = 3'b000, lks = 3'b000;
  reg [7:0] rx_n = 8'd0, tx_n = 8'd0;
  always @(posedge clk) begin
    cts <= {cts[1:0], ecmd_t}; nts <= {nts[1:0], ecnt_t}; lks <= {lks[1:0], elink};
    if (nts[2] != nts[1]) begin rx_n <= erx; tx_n <= etx; end
  end
  wire link = lks[2];

  // ================================================================================================================ the card: logo, then CONFIG.TXT
  // S_WAIT the card is starting up; S_CLEAR clear the logo (40 960 clocks); S_LOGO read the BMP (as in the Logo breaker: decoded as it
  // arrives, centred in 320 x 128); S_CFG read CONFIG.TXT (once, after the first logo); S_IDLE done (the L key starts S_CLEAR again).
  // The first logo is always SIMILERA.BMP. dm_sdfat streams the file's bytes: `ob` with `ob_ok` and the offset `oidx`.
  localparam [2:0] S_WAIT = 0, S_CLEAR = 1, S_LOGO = 2, S_CFG = 3, S_IDLE = 4;
  reg [2:0] ss = S_WAIT;
  reg sel = 1'b0, ld_start = 1'b0, cfg_tried = 1'b0, logo_ok = 1'b0;
  reg [2:0] lerr = 3'd0;                               // 0 ok, 1..4 the card's error, 5 not a 16-colour BMP
  reg [1:0] cfg_st = 2'd0;                             // 0 not read yet, 1 ok, 2 no file (or not readable), 3 no digit after an "=" in it
  reg cfg_eq = 1'b0;                                   // the bytes just after an "="
  reg [1:0] cfg_n = 2'd0;                              // digits taken so far (at most 2)
  reg [6:0] cfg_al = 7'd0;                             // the alarm read from the file
  wire [87:0] fname = (ss == S_CFG) ? "CONFIG  TXT" : sel ? "SAJIDLABBMP" : "SIMILERABMP";
  wire card_ready, card_busy, card_done;
  wire [2:0] card_err;
  wire [31:0] fsize, oidx;
  wire [15:0] nblk, blk_done;
  wire [7:0] ob;
  wire ob_ok;
  // SCK at most 400 kHz for the start-up (SLOW_DIV 250 at 100 MHz, 64 at 25 MHz), then 25 MHz in board simulation, 12.5 MHz on the board
  dm_sdfat #(.SLOW_DIV(2 * ((CLK_HZ + 799999) / 800000)), .FAST_DIV(SIM ? 4 : 2)) card (.clk(clk), .SD_RESET(SD_RESET), .SD_SCK(SD_SCK), .SD_CMD(SD_CMD), .SD_DAT(SD_DAT), .start(ld_start), .name(fname),
    .ready(card_ready), .busy(card_busy), .done(card_done), .err(card_err), .fsize(fsize), .nblk(nblk), .blk_done(blk_done), .ob(ob), .ob_ok(ob_ok),
    .oidx(oidx));
  reg [3:0] fb [0:40959];                              // the logo: 320 x 128 colour indices (address y * 320 + x)
  reg [11:0] pal [0:15];                               // the BMP's palette as 12-bit RGB (4 bits a colour, as the VGA port)
  reg [15:0] ca = 16'd0;                               // the clear address
  // the BMP header and the pixel stream. Header offsets: 10 pixel data offset, 14 header size (40 = BITMAPINFOHEADER), 18 width, 22 height,
  // 28 bits a pixel, 30 compression (0 = none), all little-endian; the palette is at 54..117 (16 entries of blue, green, red, 0). The rows
  // start at the pixel data offset, the bottom row first, two pixels a byte (the left one in the high nibble), each row padded to 4 bytes.
  // fb has one write port, so a byte's two pixels go in on two clocks: the high nibble at once, the low nibble (`lo_*`) a clock later.
  reg [31:0] b_off = 32'd0, b_w = 32'd0, b_h = 32'd0, b_hsz = 32'd0, b_comp = 32'd0;
  reg [15:0] b_bpp = 16'd0;
  reg [7:0] pb = 8'd0, pg = 8'd0;
  reg hdr_ok = 1'b0;
  reg [8:0] x0 = 9'd0, cbx = 9'd0;
  reg [6:0] y0 = 7'd0;
  reg [7:0] row = 8'd0;
  reg lo_pend = 1'b0, wr_en = 1'b0;
  reg [3:0] lo_pix = 4'd0, wr_d = 4'd0;
  reg [15:0] lo_addr = 16'd0, wr_a = 16'd0;
  // fb is block RAM: one write port (this block; the clear and the card's pixels both go through wr_*) and one clocked read port (`fq`)
  always @(posedge clk) if (wr_en) fb[wr_a] <= wr_d;
  wire [8:0] rowbytes = ((b_w[8:0] + 9'd7) >> 3) << 2; // bytes a BMP row: width / 2 rounded up to a multiple of 4
  wire [7:0] yy = {1'b0, y0} + b_h[7:0] - 8'd1 - row;  // the logo row of this BMP row (rows are stored bottom-up)
  wire [9:0] xx = {1'b0, x0} + {cbx, 1'b0};            // the logo column of the byte's left pixel
  wire [15:0] a_hi = {yy, 8'd0} + {2'd0, yy, 6'd0} + {6'd0, xx};                  // yy * 320 + xx (256 + 64: shifts, no multiplier)

  // The station's control: one always block. Requests to the other modules are one-clock pulses (cleared here, set below).
  always @(posedge clk) begin
    ld_start <= 1'b0; q_rd <= 1'b0; q_wr <= 1'b0; wr_en <= 1'b0;
    // the flash: one read at start-up; a calibration is used if it starts with A5h and its alarm is 0..99
    if (!q_init && !q_busy) begin q_init <= 1'b1; q_rd <= 1'b1; end
    if (q_done && fl == F_READ) begin
      if (q_q[31:24] == 8'hA5 && q_q[22:16] <= 7'd99) begin fl <= F_OK; alarm <= q_q[22:16]; tare_x <= q_q[15:8]; tare_y <= q_q[7:0]; end
      else fl <= F_NONE;
    end
    if (q_done && fl == F_SAVING) fl <= F_SAVED;
    // keys (scan code set 2, presses only): T 2Ch, S 1Bh, L 4Bh, the digits (kdig); a digit shifts in: alarm = (alarm % 10) * 10 + digit
    // (alarm % 10 is the ones digit dm_dec keeps of value 16)
    if (kvalid && kmake) begin
      klast <= kcode;
      if (kcode == 8'h2C) begin tare_x <= ax; tare_y <= ay; end                                         // T
      else if (kcode == 8'h1B && FLASH_WR != 0 && !q_busy && fl != F_READ) begin q_wr <= 1'b1; fl <= F_SAVING; end     // S
      else if (kcode == 8'h4B && ss == S_IDLE && lerr != 3'd1 && lerr != 3'd2) begin sel <= ~sel; ss <= S_CLEAR; ca <= 16'd0; end  // L
      else if (kdig(kcode) != 5'd31) begin alarm <= {3'd0, dec[24 * 16 +: 4]} * 7'd10 + kdig(kcode); al_user <= 1'b1; end
    end
    // buttons (once a frame), Ethernet commands, CPU RESET
    // The arrows move the selection inside the 3 x 2 grid of tiles (no wrap-around); BTNC toggles the hold.
    if (ftick) begin
      bprev <= {BTNU, BTND, BTNL, BTNR, BTNC};
      if (BTNL && !bprev[2] && sel_t != 3'd0 && sel_t != 3'd3) sel_t <= sel_t - 3'd1;
      if (BTNR && !bprev[1] && sel_t != 3'd2 && sel_t != 3'd5) sel_t <= sel_t + 3'd1;
      if (BTNU && !bprev[4] && sel_t >= 3'd3) sel_t <= sel_t - 3'd3;
      if (BTND && !bprev[3] && sel_t < 3'd3) sel_t <= sel_t + 3'd3;
      if (BTNC && !bprev[0]) hold <= ~hold;
    end
    if (cts[2] != cts[1]) begin
      lcmd <= ecmd;
      if (ecmd >= "1" && ecmd <= "6") sel_t <= ecmd[2:0] - 3'd1;
      else if (ecmd == "H") hold <= ~hold;
    end
    if (rst_rel) begin hold <= 1'b0; tare_x <= 8'sd0; tare_y <= 8'sd0; end
    case (ss)
      // the card is ready: load the logo; the card failed to start (no card): nothing to read, lerr says why
      S_WAIT: if (card_ready) begin ss <= S_CLEAR; ca <= 16'd0; end
              else if (card_done && card_err != 3'd0) begin lerr <= card_err; ss <= S_IDLE; end
      S_CLEAR: begin
          wr_en <= 1'b1; wr_a <= ca; wr_d <= 4'd0; ca <= ca + 16'd1; logo_ok <= 1'b0;
          if (ca == 16'd40959) begin ld_start <= 1'b1; ss <= S_LOGO; hdr_ok <= 1'b0; row <= 8'd0; cbx <= 9'd0; end
        end
      // each byte of the file: the header fields, the palette, then the pixels (two a byte); at byte 34 the header is checked
      // (4 bits a pixel, no compression, a 40-byte header, 1..320 x 1..128, pixels after the palette) and the logo is centred (x0, y0)
      S_LOGO: begin
          if (ob_ok) begin
            case (oidx)
              32'd10, 32'd11, 32'd12, 32'd13: b_off <= {ob, b_off[31:8]};
              32'd14, 32'd15, 32'd16, 32'd17: b_hsz <= {ob, b_hsz[31:8]};
              32'd18, 32'd19, 32'd20, 32'd21: b_w <= {ob, b_w[31:8]};
              32'd22, 32'd23, 32'd24, 32'd25: b_h <= {ob, b_h[31:8]};
              32'd28, 32'd29: b_bpp <= {ob, b_bpp[15:8]};
              32'd30, 32'd31, 32'd32, 32'd33: b_comp <= {ob, b_comp[31:8]};
              32'd34: begin
                hdr_ok <= b_bpp == 16'd4 && b_comp == 32'd0 && b_hsz == 32'd40 && b_w != 32'd0 && b_w <= 32'd320 && b_h != 32'd0 && b_h <= 32'd128 && b_off >= 32'd118;
                x0 <= (9'd320 - b_w[8:0]) >> 1; y0 <= (7'd127 - b_h[6:0] + 7'd1) >> 1;
              end
              default: ;
            endcase
            if (oidx >= 32'd54 && oidx < 32'd118) case (oidx[1:0])
              2'd2: pb <= ob;                                  // 54 + 4i: blue, green, red, reserved
              2'd3: pg <= ob;
              2'd0: pal[(oidx[7:0] - 8'd54) >> 2] <= {ob[7:4], pg[7:4], pb[7:4]};
              default: ;
            endcase
            if (hdr_ok && oidx >= b_off && row < b_h[7:0]) begin
              if ({cbx, 1'b0} < b_w[9:0]) begin wr_en <= 1'b1; wr_a <= a_hi; wr_d <= ob[7:4]; end
              lo_pend <= ({cbx, 1'b0} + 10'd1 < b_w[9:0]); lo_pix <= ob[3:0]; lo_addr <= a_hi + 16'd1;
              if (cbx == rowbytes - 9'd1) begin cbx <= 9'd0; row <= row + 8'd1; end else cbx <= cbx + 9'd1;
            end
          end else if (lo_pend) begin lo_pend <= 1'b0; wr_en <= 1'b1; wr_a <= lo_addr; wr_d <= lo_pix; end
          // the end of the file: the logo shows if the card read it and the header was right; then CONFIG.TXT once, unless the card or
          // its file system failed (err 1 or 2)
          if (card_done && !ob_ok && !lo_pend && !wr_en) begin
            logo_ok <= card_err == 3'd0 && hdr_ok;
            lerr <= (card_err != 3'd0) ? card_err : hdr_ok ? 3'd0 : 3'd5;
            if (!cfg_tried && card_err != 3'd1 && card_err != 3'd2) begin
              cfg_tried <= 1'b1; ss <= S_CFG; ld_start <= 1'b1; cfg_eq <= 1'b0; cfg_n <= 2'd0; cfg_al <= 7'd0;
            end else ss <= S_IDLE;
          end
        end
      // CONFIG.TXT: after an "=", up to two digits make the alarm; any other byte ends the number. At the end the alarm is taken from
      // the file only if the flash had no calibration and no alarm was typed.
      S_CFG: begin
          if (ob_ok && oidx < fsize) begin
            if (ob == "=") cfg_eq <= 1'b1;
            else if (cfg_eq && ob >= "0" && ob <= "9" && cfg_n != 2'd2) begin cfg_al <= cfg_al * 7'd10 + (ob[6:0] - 7'd48); cfg_n <= cfg_n + 2'd1; end
            else if (cfg_eq) cfg_eq <= 1'b0;
          end
          if (card_done) begin
            ss <= S_IDLE;
            if (card_err != 3'd0) cfg_st <= 2'd2;
            else if (cfg_n == 2'd0) cfg_st <= 2'd3;
            else begin cfg_st <= 2'd1; if (fl != F_OK && !al_user) alarm <= cfg_al; end
          end
        end
      default: ;
    endcase
  end

  // ================================================================================================================ traces (52 points each)
  // Three histories, each 52 bars of 0..143 pixels: th the temperature (one point a demo second), mh the microphone level and xh the VAUX3
  // code (one point a frame). New points enter at index 51 (the right end) and the others shift left; nothing moves while holding.
  wire signed [12:0] t13 = traw[15:3];                 // the ADT7420's 13-bit two's complement value, 1/16 degree C a step
  wire tneg = t13 < 0;
  wire [12:0] tabs = tneg ? -t13 : t13;
  wire [16:0] t10 = (tabs * 10 + 8) >> 4;              // tenths of a degree
  wire [21:0] diek = xt * 12'd504;                     // die temperature: code * 504 / 4096 - 273 (UG480: 503.975 and 273.15)
  wire [9:0] die_c = (diek[21:12] >= 10'd273) ? diek[21:12] - 10'd273 : 10'd0;
  wire [21:0] mvx = xv3 * 10'd1000;                    // VAUX3 in mV (1 V full scale)
  wire [9:0] mv = mvx[21:12];
  wire alarm_on = tok && !tneg && t10 >= alarm * 10;   // the sensor answered and the temperature is at or above the alarm
  wire [7:0] tval = (tneg || t10 < 17'd200) ? 8'd0 : (t10 - 17'd200 > 17'd143) ? 8'd143 : t10[7:0] - 8'd200;  // 20.0 .. 34.3 C
  wire [7:0] mval = {mic, 1'b0} > 8'd143 ? 8'd143 : {mic, 1'b0};             // 2 pixels a level step
  wire [19:0] xsc = xv3 * 8'd143;                                              // 0..1 V as 0..142 pixels (bits 19..12)
  reg [7:0] th [0:51], mh [0:51], xh [0:51];
  reg hinit = 1'b0;                                    // the first clock clears the histories (and so does CPU RESET)
  integer i;
  always @(posedge clk) begin
    if (!hinit || rst_rel) begin
      hinit <= 1'b1;
      for (i = 0; i < 52; i = i + 1) begin th[i] <= 8'd0; mh[i] <= 8'd0; xh[i] <= 8'd0; end
    end else if (!hold) begin
      if (dsec) begin for (i = 0; i < 51; i = i + 1) th[i] <= th[i + 1]; th[51] <= tval; end
      if (ftick) begin
        for (i = 0; i < 51; i = i + 1) begin mh[i] <= mh[i + 1]; xh[i] <= xh[i + 1]; end
        mh[51] <= mval; xh[51] <= xsc[19:12];
      end
    end
  end

  // ================================================================================================================ numbers as text, once a frame
  // Each value is turned into ASCII digits once a frame. The decimal digits come from dm_dec (dm_dec.v), which converts the values below
  // in turn with one small converter: written as v / 10, v % 10 ... each would be a full divider (the first board build ran out of logic
  // on them). The values: 0 t10, 1 frame_n + 1, 2 dsec_n, 3 freq, 4 SW, 5 |axt|, 6 |ayt|, 7 |az|, 8 |tare_x|, 9 |tare_y|, 10 die_c,
  // 11 xv3, 12 mic, 13 mv, 14 rx_n, 15 tx_n, 16 alarm, 17 blk_done (each zero-extended to 17 bits).
  // `DV(k): value k's six BCD digits; dg(b, d): digit d (0 the ones) of those in ASCII; a2..a5: the last 2..5 digits; s3: a sign and 3
  // digits; hx: a hex digit; bits16: 16 bits. (The functions take the digits as an argument: Yosys refuses a function that reads a signal
  // of the module when it is called with constant arguments.)
  function [7:0] mag(input [7:0] v); mag = v[7] ? (~v + 8'd1) : v; endfunction   // a signed byte's magnitude (128 for -128)
  dm_dec #(.N(NDEC)) decs (.clk(clk), .bcd(dec), .vals({{1'd0, blk_done}, {10'd0, alarm}, {9'd0, tx_n}, {9'd0, rx_n}, {7'd0, mv}, {10'd0, mic},
    {5'd0, xv3}, {7'd0, die_c}, {9'd0, mag(tare_y)}, {9'd0, mag(tare_x)}, {9'd0, mag(az)}, {9'd0, mag(ayt)}, {9'd0, mag(axt)}, {1'd0, SW},
    {1'd0, freq[15:0]}, {1'd0, dsec_n}, {1'd0, frame_n + 16'd1}, t10}));
`define DV(k) dec[24 * (k) +: 24]
  function [7:0] dg(input [23:0] b, input integer d); dg = 8'd48 + b[4 * d +: 4]; endfunction
  function [15:0] a2(input [23:0] b); a2 = {dg(b, 1), dg(b, 0)}; endfunction
  function [23:0] a3(input [23:0] b); a3 = {dg(b, 2), dg(b, 1), dg(b, 0)}; endfunction
  function [31:0] a4(input [23:0] b); a4 = {dg(b, 3), dg(b, 2), dg(b, 1), dg(b, 0)}; endfunction
  function [39:0] a5(input [23:0] b); a5 = {dg(b, 4), dg(b, 3), dg(b, 2), dg(b, 1), dg(b, 0)}; endfunction
  function [31:0] s3(input neg, input [23:0] b); s3 = {neg ? "-" : "+", a3(b)}; endfunction   // a signed byte: sign and three digits
  function [7:0] hx(input [3:0] n); hx = (n < 4'd10) ? 8'd48 + n : 8'd55 + n; endfunction
  function [127:0] bits16(input [15:0] v);
    integer k;
    begin for (k = 0; k < 16; k = k + 1) bits16[8 * k +: 8] = v[k] ? "1" : "0"; end
  endfunction
  reg [39:0] s_t = " --.-", s_frame = "00000", s_dsec = "00000", s_fq = "00000", s_sw = "00000";
  reg [31:0] s_x = "+000", s_y = "+000", s_z = "+000", s_tx = "+000", s_ty = "+000", s_die = "+000", s_xv = "0000";
  reg [23:0] s_mic = "000", s_mv = "000", s_rx = "000", s_txn = "000";
  reg [15:0] s_al = "30";
  reg [63:0] s_card = "WAIT... ", s_fl = "READING.";
  reg [127:0] s_swb = {16{"0"}};
  reg [39:0] s_btn = "00000";
  reg [31:0] s_jd = "0000", s_cfg = "... ", s_link = "OFF ";
  // s_t: the temperature (" --.-" when the sensor does not answer); s_x, s_y: the tilt minus the tare; s_card, s_fl, s_cfg, s_link: status words
  always @(posedge clk) if (ftick) begin
    s_t <= tok ? {tneg ? "-" : "+", dg(`DV(0), 2), dg(`DV(0), 1), ".", dg(`DV(0), 0)} : " --.-";            // t10 is tenths: tens, ones, ".", tenths
    s_frame <= a5(`DV(1)); s_dsec <= a5(`DV(2)); s_fq <= a5(`DV(3)); s_sw <= a5(`DV(4));
    s_x <= s3(axt[7], `DV(5)); s_y <= s3(ayt[7], `DV(6)); s_z <= s3(az[7], `DV(7)); s_tx <= s3(tare_x[7], `DV(8)); s_ty <= s3(tare_y[7], `DV(9));
    s_die <= {"+", a3(`DV(10))}; s_xv <= a4(`DV(11));
    s_mic <= a3(`DV(12)); s_mv <= a3(`DV(13)); s_rx <= a3(`DV(14)); s_txn <= a3(`DV(15));
    s_al <= a2(`DV(16));
    s_card <= (ss == S_WAIT) ? "WAIT... " : (ss == S_CLEAR) ? "CLEAR.. " : (ss == S_LOGO) ? {"LOAD ", a2(`DV(17)), " "} : (ss == S_CFG) ? "CONFIG.."
            : (lerr == 3'd0) ? "OK      " : (lerr == 3'd1) ? "NO CARD " : (lerr == 3'd2) ? "NOT FAT " : (lerr == 3'd3) ? "NO FILE "
            : (lerr == 3'd4) ? "READ ERR" : "BAD BMP ";
    s_fl <= (fl == F_READ) ? "READING." : (fl == F_OK) ? "CAL OK  " : (fl == F_NONE) ? "NO CAL  " : (fl == F_SAVING) ? "SAVING.." : "SAVED   ";
    s_cfg <= (cfg_st == 2'd0) ? "... " : (cfg_st == 2'd1) ? "OK  " : (cfg_st == 2'd2) ? "NONE" : "BAD ";
    s_link <= !eth_on ? "OFF " : link ? "UP  " : "DOWN";
    s_swb <= bits16(SW);
    s_btn <= {BTNU ? "1" : "0", BTND ? "1" : "0", BTNL ? "1" : "0", BTNR ? "1" : "0", BTNC ? "1" : "0"};
    s_jd <= {JD[0] === 1'b1 ? "1" : "0", JD[1] === 1'b1 ? "1" : "0", JD[2] === 1'b1 ? "1" : "0", JD[3] === 1'b1 ? "1" : "0"};
  end

  // ================================================================================================================ the text: 80 x 40 cells
  // characters: 0..9, A..Z (10..35), space 36, . 37, / 38, - 39, + 40, : 41, = 42; a 3x5 font drawn 2x (6x10 in an 8x12 cell)
  // The screen's text is a RAM of 80 x 40 character codes (tram, 3200 cells); chr: ASCII to character code.
  function [5:0] chr(input [7:0] a);
    if (a >= "0" && a <= "9") chr = a - 8'd48;
    else if (a >= "A" && a <= "Z") chr = a - 8'd55;
    else if (a == ".") chr = 6'd37; else if (a == "/") chr = 6'd38; else if (a == "-") chr = 6'd39; else if (a == "+") chr = 6'd40;
    else if (a == ":") chr = 6'd41; else if (a == "=") chr = 6'd42;
    else chr = 6'd36;
  endfunction
  // the font: five rows of three pixels, the top row in bits 14..12, a row's left pixel first
  function [14:0] glyph(input [5:0] c);
    case (c)
      6'd0: glyph = 15'b111_101_101_101_111; 6'd1: glyph = 15'b010_110_010_010_111; 6'd2: glyph = 15'b111_001_111_100_111;
      6'd3: glyph = 15'b111_001_111_001_111; 6'd4: glyph = 15'b101_101_111_001_001; 6'd5: glyph = 15'b111_100_111_001_111;
      6'd6: glyph = 15'b111_100_111_101_111; 6'd7: glyph = 15'b111_001_001_010_010; 6'd8: glyph = 15'b111_101_111_101_111;
      6'd9: glyph = 15'b111_101_111_001_111; 6'd10: glyph = 15'b010_101_111_101_101; 6'd11: glyph = 15'b110_101_110_101_110;
      6'd12: glyph = 15'b011_100_100_100_011; 6'd13: glyph = 15'b110_101_101_101_110; 6'd14: glyph = 15'b111_100_110_100_111;
      6'd15: glyph = 15'b111_100_110_100_100; 6'd16: glyph = 15'b011_100_101_101_011; 6'd17: glyph = 15'b101_101_111_101_101;
      6'd18: glyph = 15'b111_010_010_010_111; 6'd19: glyph = 15'b001_001_001_101_010; 6'd20: glyph = 15'b101_101_110_101_101;
      6'd21: glyph = 15'b100_100_100_100_111; 6'd22: glyph = 15'b101_111_111_101_101; 6'd23: glyph = 15'b110_101_101_101_101;
      6'd24: glyph = 15'b010_101_101_101_010; 6'd25: glyph = 15'b110_101_110_100_100; 6'd26: glyph = 15'b010_101_101_110_011;
      6'd27: glyph = 15'b110_101_110_101_101; 6'd28: glyph = 15'b011_100_010_001_110; 6'd29: glyph = 15'b111_010_010_010_010;
      6'd30: glyph = 15'b101_101_101_101_111; 6'd31: glyph = 15'b101_101_101_101_010; 6'd32: glyph = 15'b101_101_111_111_101;
      6'd33: glyph = 15'b101_101_010_101_101; 6'd34: glyph = 15'b101_101_010_010_010; 6'd35: glyph = 15'b111_001_010_100_111;
      6'd37: glyph = 15'b000_000_000_000_010; 6'd38: glyph = 15'b001_001_010_100_100; 6'd39: glyph = 15'b000_000_111_000_000;
      6'd40: glyph = 15'b000_010_111_010_000; 6'd41: glyph = 15'b000_010_000_010_000; 6'd42: glyph = 15'b000_111_000_111_000;
      default: glyph = 15'd0;
    endcase
  endfunction
  // The fields: an address (row * 80 + column) and up to 32 characters (a string, right-aligned: the zero bytes in front are skipped).
  // The writer copies every field into the text RAM after each frame tick (32 clocks a field).
  // 30 fields x 32 clocks = 960 clocks, done well inside the vertical blanking. Fields 0..8 are the title bar (right of the logo), then
  // two lines a tile (its name and its values), more for tiles 5 and 6.
  localparam integer NF = 30;
  reg [5:0] fi = 6'd0;
  reg [4:0] fk = 5'd0;
  reg [5:0] fc = 6'd0;
  reg wact = 1'b0;
  reg [11:0] f_addr;
  reg [255:0] f_str;
  always @* begin
    f_addr = 12'd0; f_str = 256'd0;
    case (fi)
      6'd0:  begin f_addr = 1 * 80 + 42;  f_str = "SIMILERA LAB STATION"; end
      6'd1:  begin f_addr = 2 * 80 + 42;  f_str = "NEXYS A7-100T  ALL PARTS AT ONCE"; end
      6'd2:  begin f_addr = 4 * 80 + 42;  f_str = {"LOGO ", sel ? "SAJIDLAB" : "SIMILERA", ".BMP"}; end
      6'd3:  begin f_addr = 5 * 80 + 42;  f_str = {"CARD ", s_card, "  CONFIG ", s_cfg}; end
      6'd4:  begin f_addr = 6 * 80 + 42;  f_str = {"FRAME ", s_frame, "  SECOND ", s_dsec}; end
      6'd5:  begin f_addr = 7 * 80 + 42;  f_str = {"ALARM ", s_al, " C  TARE X", s_tx, " Y", s_ty}; end
      6'd6:  begin f_addr = 8 * 80 + 42;  f_str = {"FLASH ", s_fl}; end
      6'd7:  begin f_addr = 9 * 80 + 42;  f_str = {"HOLD ", hold ? "ON " : "OFF", "  SELECTED TILE ", 8'd49 + {5'd0, sel_t}}; end
      6'd8:  begin f_addr = 10 * 80 + 42; f_str = "T TARE 0-9 ALARM S SAVE L LOGO"; end
      6'd9:  begin f_addr = 11 * 80 + 1;  f_str = "1 TEMPERATURE  ADT7420"; end
      6'd10: begin f_addr = 12 * 80 + 1;  f_str = {"T", s_t, " C   ALARM ", s_al, " C"}; end
      6'd11: begin f_addr = 11 * 80 + 28; f_str = "2 TILT  ADXL362"; end
      6'd12: begin f_addr = 12 * 80 + 28; f_str = {"X", s_x, " Y", s_y, " Z", s_z}; end
      6'd13: begin f_addr = 11 * 80 + 55; f_str = "3 MICROPHONE  PDM"; end
      6'd14: begin f_addr = 12 * 80 + 55; f_str = {"LEVEL ", s_mic, "  FREQ ", s_fq, " HZ"}; end
      6'd15: begin f_addr = 25 * 80 + 1;  f_str = "4 XADC  VAUX3"; end
      6'd16: begin f_addr = 26 * 80 + 1;  f_str = {"V0.", s_mv, " V   DIE ", s_die, " C"}; end
      6'd17: begin f_addr = 25 * 80 + 28; f_str = "5 ETHERNET  RMII"; end
      6'd18: begin f_addr = 26 * 80 + 28; f_str = {"LINK ", s_link}; end
      6'd19: begin f_addr = 28 * 80 + 28; f_str = {"RX ", s_rx, "  TX ", s_txn}; end
      6'd20: begin f_addr = 29 * 80 + 28; f_str = "BOARD 192.168.1.10"; end
      6'd21: begin f_addr = 30 * 80 + 28; f_str = "STATUS UDP 5005  CMD 5006"; end
      6'd22: begin f_addr = 31 * 80 + 28; f_str = {"LAST COMMAND ", hx(lcmd[7:4]), hx(lcmd[3:0])}; end
      6'd23: begin f_addr = 25 * 80 + 55; f_str = "6 SWITCHES AND PORTS"; end
      6'd24: begin f_addr = 26 * 80 + 55; f_str = {"SW ", s_swb}; end
      6'd25: begin f_addr = 28 * 80 + 55; f_str = {"BTN UDLRC ", s_btn}; end
      6'd26: begin f_addr = 29 * 80 + 55; f_str = {"PMOD JD ", s_jd}; end
      6'd27: begin f_addr = 30 * 80 + 55; f_str = {"KEY ", hx(klast[7:4]), hx(klast[3:0])}; end
      6'd28: begin f_addr = 31 * 80 + 55; f_str = {"SERIAL LINES ", s_dsec}; end
      6'd29: begin f_addr = 32 * 80 + 55; f_str = "115200 BAUD  CSV"; end
      default: ;
    endcase
  end
  wire [7:0] fch = f_str[8 * (31 - fk) +: 8];
  // At start-up the RAM is filled with spaces (3200 clocks, `tready`); then, after each frame tick, field fi's characters fk = 0..31 are
  // written from f_addr on, the zero bytes skipped (fc counts the characters written).
  reg [5:0] tram [0:3199];
  reg [11:0] tclr = 12'd0;
  reg tready = 1'b0;
  // tram is block RAM: one write port (the spaces at start-up, else the fields' characters) and one clocked read port (the screen)
  wire t_we = !tready || (wact && fch != 8'd0);
  wire [11:0] t_wa = !tready ? tclr : f_addr + {6'd0, fc};
  wire [5:0] t_wd = !tready ? 6'd36 : chr(fch);
  always @(posedge clk) if (t_we) tram[t_wa] <= t_wd;
  always @(posedge clk) begin
    if (!tready) begin tclr <= tclr + 12'd1; if (tclr == 12'd3199) tready <= 1'b1; end
    else if (ftick && !wact) begin wact <= 1'b1; fi <= 6'd0; fk <= 5'd0; fc <= 6'd0; end
    else if (wact) begin
      if (fch != 8'd0) fc <= fc + 6'd1;
      if (fk == 5'd31) begin fk <= 5'd0; fc <= 6'd0; if (fi == NF - 1) wact <= 1'b0; else fi <= fi + 6'd1; end
      else fk <= fk + 5'd1;
    end
  end

  // ================================================================================================================ the picture
  // tiles: columns x 0..207, 216..423, 432..639; rows y 132..299, 300..467; a tile's plot area is its y 24..166
  // The title bar is y 0..131: the logo at x 0..319, y 2..129 (only once it was read), the text to its right. In a tile, (lx, ly) is the
  // position from its top-left corner; the first text line (ly < 12) is its heading.
  // Tile 2 (tilt): a bubble (11 x 11) in a 128 x 128 box centred at (72, 94), +-56 counts of the tared tilt; three bars x, y, z from the
  // centre line x = 176, half a pixel a count, at most 30 pixels each way. The positions are worked out once a frame.
  reg [7:0] bub_x = 8'd72, bub_y = 8'd94, xb_lo = 8'd176, xb_hi = 8'd176, yb_lo = 8'd176, yb_hi = 8'd176, zb_lo = 8'd176, zb_hi = 8'd176;
  // c + v, with v limited to -lim..lim
  function [7:0] cpos(input [7:0] c, input signed [7:0] v, input integer lim);
    integer t;
    begin t = v; if (t > lim) t = lim; if (t < -lim) t = -lim; cpos = c + t; end
  endfunction
  // a bar's two ends {low, high} from the centre 176 for the value v (v / 2 pixels, to the left when negative)
  function [15:0] bar(input signed [7:0] v);
    reg [7:0] e;
    begin e = cpos(8'd176, v >>> 1, 30); bar = v[7] ? {e, 8'd176} : {8'd176, e}; end
  endfunction
  always @(posedge clk) if (ftick) begin
    bub_x <= cpos(8'd72, axt, 56); bub_y <= cpos(8'd94, ayt, 56);
    {xb_lo, xb_hi} <= bar(axt); {yb_lo, yb_hi} <= bar(ayt); {zb_lo, zb_hi} <= bar(az);
  end
  // a one-pixel line at k: with SIM = 1 at k or k - 1 (one of the two is drawn), else at k
  function at(input [9:0] a, input [9:0] k); at = SIM ? (a[9:1] == k[9:1]) : (a == k); endfunction
  wire [6:0] cx = px[9:3];                             // the text column (8 pixels each); cy, ry come from the video timing
  wire [11:0] ta = {cy, 6'd0} + {2'd0, cy, 4'd0} + {5'd0, cx};              // cy * 80 + cx
  wire in_logo = px < 10'd320 && py >= 10'd2 && py < 10'd130;
  wire [9:0] lyv = py - 10'd2;
  wire [15:0] fa = {lyv[7:0], 8'd0} + {2'd0, lyv[7:0], 6'd0} + {6'd0, px};   // (py - 2) * 320 + px
  wire [1:0] tc = (px < 10'd208) ? 2'd0 : (px >= 10'd216 && px < 10'd424) ? 2'd1 : (px >= 10'd432 && px < 10'd640) ? 2'd2 : 2'd3;
  wire [1:0] tr = (py >= 10'd132 && py < 10'd300) ? 2'd0 : (py >= 10'd300 && py < 10'd468) ? 2'd1 : 2'd3;
  wire in_tile = tc != 2'd3 && tr != 2'd3;
  wire [9:0] lx = px - ((tc == 2'd0) ? 10'd0 : (tc == 2'd1) ? 10'd216 : 10'd432);
  wire [9:0] ly = py - ((tr == 2'd0) ? 10'd132 : 10'd300);
  wire [2:0] tix = {1'b0, tr} * 3'd3 + {1'b0, tc};    // the tile under the pixel, 0..5
  wire border = in_tile && (at(lx, 10'd0) || at(lx, 10'd207) || at(ly, 10'd0) || at(ly, 10'd167));
  wire [5:0] pi = lx[7:2];                             // the history point under the pixel (4 pixels each: a 3-pixel bar and a gap; SIM = 1: 1 and 1)
  wire [7:0] hv = (tix == 3'd0) ? th[pi] : (tix == 3'd2) ? mh[pi] : xh[pi];
  reg plot_on;
  reg [11:0] pcol;
  // the plots: tiles 1, 3 and 4 draw their history as bars from the bottom (ly 166) up; tile 2 draws the bubble level and the bars.
  // Tiles 5 and 6 are text only.
  always @* begin
    plot_on = 1'b0; pcol = 12'h000;
    if (in_tile) case (tix)
      3'd0, 3'd2, 3'd3:
        if (ly >= 10'd24 && ly <= 10'd166 && lx >= 10'd2 && lx < 10'd206 && (SIM ? !lx[1] : lx[1:0] != 2'd3) && (8'd166 - ly[7:0]) < hv) begin
          plot_on = 1'b1; pcol = (tix == 3'd0) ? 12'hf84 : (tix == 3'd2) ? 12'h4f4 : 12'h4cf;
        end
      3'd1:
        if (lx + 10'd5 >= {2'd0, bub_x} && lx <= {2'd0, bub_x} + 10'd5 && ly + 10'd5 >= {2'd0, bub_y} && ly <= {2'd0, bub_y} + 10'd5) begin plot_on = 1'b1; pcol = 12'h4f4; end
        else if (lx >= 10'd8 && lx <= 10'd135 && ly >= 10'd30 && ly <= 10'd157 && (at(lx, 10'd8) || at(lx, 10'd135) || at(ly, 10'd30) || at(ly, 10'd157))) begin plot_on = 1'b1; pcol = 12'haaa; end
        else if (lx >= 10'd8 && lx <= 10'd135 && ly >= 10'd30 && ly <= 10'd157 && (at(lx, 10'd72) || at(ly, 10'd94))) begin plot_on = 1'b1; pcol = 12'h557; end
        else if (ly >= 10'd40 && ly < 10'd52 && lx >= {2'd0, xb_lo} && lx <= {2'd0, xb_hi}) begin plot_on = 1'b1; pcol = 12'hf44; end
        else if (ly >= 10'd84 && ly < 10'd96 && lx >= {2'd0, yb_lo} && lx <= {2'd0, yb_hi}) begin plot_on = 1'b1; pcol = 12'h4f4; end
        else if (ly >= 10'd128 && ly < 10'd140 && lx >= {2'd0, zb_lo} && lx <= {2'd0, zb_hi}) begin plot_on = 1'b1; pcol = 12'h48f; end
        else if (at(lx, 10'd176) && ly >= 10'd36 && ly < 10'd144) begin plot_on = 1'b1; pcol = 12'h888; end
      default: ;
    endcase
  end
  // stage 1: the text RAM, the logo, the layers; stage 2: the colour out (the sync lines are delayed the same)
  // Both stages advance with the pixel enable `en`, so the picture and HS/VS are two pixels late. Front to back: the logo, text (yellow
  // in the selected tile's heading, light blue in other headings, else white), tile borders (yellow when selected), plots, backgrounds.
  reg [5:0] tq = 6'd36;
  reg [3:0] fq = 4'd0;
  reg s_vis = 1'b0, s_logo = 1'b0, s_title = 1'b0, s_tile = 1'b0, s_sel = 1'b0, s_head = 1'b0, s_border = 1'b0, s_plot = 1'b0, s_hs = 1'b1, s_vs = 1'b1;
  reg [11:0] s_pcol = 12'd0;
  reg [1:0] s_gc = 2'd0;
  reg [3:0] s_ry = 4'd0;
  always @(posedge clk) if (en) begin
    tq <= tready ? tram[ta] : 6'd36; fq <= fb[fa];
    s_vis <= vis0; s_logo <= in_logo && logo_ok; s_title <= py < 10'd132; s_tile <= in_tile; s_sel <= in_tile && tix == sel_t;
    s_head <= in_tile && ly < 10'd12; s_border <= border; s_plot <= plot_on; s_pcol <= pcol; s_gc <= px[2:1]; s_ry <= ry;
    s_hs <= hs0; s_vs <= vs0;
  end
  wire [14:0] gl = glyph(tq);
  wire tbit = s_ry < 4'd10 && s_gc != 2'd3 && gl[14 - (s_ry[3:1] * 3 + s_gc)];
  always @(posedge clk) if (en) begin
    VGA_HS <= s_hs; VGA_VS <= s_vs;
    if (!s_vis) {VGA_R, VGA_G, VGA_B} <= 12'h000;
    else if (s_logo) {VGA_R, VGA_G, VGA_B} <= pal[fq];
    else if (tbit) {VGA_R, VGA_G, VGA_B} <= s_head ? (s_sel ? 12'hff4 : 12'h8cf) : 12'hfff;
    else if (s_border) {VGA_R, VGA_G, VGA_B} <= s_sel ? 12'hff4 : 12'h446;
    else if (s_plot) {VGA_R, VGA_G, VGA_B} <= s_pcol;
    else if (s_title) {VGA_R, VGA_G, VGA_B} <= 12'h024;
    else if (s_tile) {VGA_R, VGA_G, VGA_B} <= 12'h012;
    else {VGA_R, VGA_G, VGA_B} <= 12'h000;
  end

  // ================================================================================================================ LEDs, display, sound, Pmod
  // RGB LED PWM: pw[12:10] steps through 8 levels every 8192 clocks (about 12 kHz at 100 MHz, 3 kHz at 25 MHz); a colour is on for `lr`, `lg`, `lb` eighths of that,
  // its tilt |a| / 8, at most 7 (reached at 56, about 0.9 g). This uses the raw tilt, not the tared one.
  reg [12:0] pw = 13'd0;
  always @(posedge clk) pw <= pw + 13'd1;
  wire [7:0] aax = ax[7] ? -ax : ax, aay = ay[7] ? -ay : ay, aaz = az[7] ? -az : az;
  wire [2:0] lr = (aax[7:3] > 5'd7) ? 3'd7 : aax[5:3], lg = (aay[7:3] > 5'd7) ? 3'd7 : aay[5:3], lb = (aaz[7:3] > 5'd7) ? 3'd7 : aaz[5:3];
  assign LED16_R = alarm_on;
  assign LED16_G = !alarm_on;
  assign LED16_B = hold;
  assign LED17_R = pw[12:10] < lr;
  assign LED17_G = pw[12:10] < lg;
  assign LED17_B = pw[12:10] < lb;
  wire [3:0] mbar = (mic >= 7'd64) ? 4'd8 : mic[6:3];  // the microphone bar: one LED for each 8 of the level, 0..8
  // LED[15:13] the selected tile 1..6 in binary, [12] off, [11] logo read, [10] hold, [9] alarm, [8] link, [7:0] the bar (LED0 first)
  always @(posedge clk) LED <= {sel_t + 3'd1, 1'b0, logo_ok, hold, alarm_on, link, 8'hFF >> (4'd8 - mbar)};
  // the 7-segment: the selected tile's value (codes of dm_seg7: 0..9, 10 C, 11 -, 12 blank)
  function [4:0] sd(input [7:0] a);
    if (a >= "0" && a <= "9") sd = a[4:0] - 5'd16; else if (a == "-") sd = 5'd11; else if (a == "C") sd = 5'd10; else sd = 5'd12;
  endfunction
  // Digit 7 is the left-most. Tile 1: " +25.0 C " style (sign blank when positive, point after the ones); tile 2: x and y (sign and 3
  // digits each); tile 3: the level (2 digits) and the frequency (5 digits); tile 4: VAUX3 in volts, "0.mmm"; tile 5: frames received and
  // sent; tile 6: the switches as a decimal number (0..65535).
  reg [39:0] digits;
  reg [7:0] dpm;
  always @* begin
    dpm = 8'd0;
    case (sel_t)
      3'd0: begin digits = {5'd12, sd(s_t[39:32]), sd(s_t[31:24]), sd(s_t[23:16]), sd(s_t[7:0]), 5'd12, 5'd10, 5'd12}; dpm = tok ? 8'b0001_0000 : 8'd0; end
      3'd1: digits = {sd(s_x[31:24]), sd(s_x[23:16]), sd(s_x[15:8]), sd(s_x[7:0]), sd(s_y[31:24]), sd(s_y[23:16]), sd(s_y[15:8]), sd(s_y[7:0])};
      3'd2: digits = {sd(s_mic[15:8]), sd(s_mic[7:0]), 5'd12, sd(s_fq[39:32]), sd(s_fq[31:24]), sd(s_fq[23:16]), sd(s_fq[15:8]), sd(s_fq[7:0])};
      3'd3: begin digits = {5'd12, 5'd12, 5'd12, 5'd12, 5'd0, sd(s_mv[23:16]), sd(s_mv[15:8]), sd(s_mv[7:0])}; dpm = 8'b0000_1000; end
      3'd4: digits = {5'd12, sd(s_rx[23:16]), sd(s_rx[15:8]), sd(s_rx[7:0]), 5'd12, sd(s_txn[23:16]), sd(s_txn[15:8]), sd(s_txn[7:0])};
      default: digits = {5'd12, 5'd12, 5'd12, sd(s_sw[39:32]), sd(s_sw[31:24]), sd(s_sw[23:16]), sd(s_sw[15:8]), sd(s_sw[7:0])};
    endcase
  end
  wire [6:0] seg;
  dm_seg7 #(.SCAN_BITS(SIM ? 14 : 12)) seg7 (.clk(clk), .digits(digits), .dp(dpm), .seg(seg), .DP(DP), .AN(AN));
  assign {CG, CF, CE, CD, CC, CB, CA} = seg;
  // the alarm tone: 1 kHz with SW1
  // (sq toggles every CLK_HZ / 2000 clocks: 50 000 at 100 MHz, 12 500 at 25 MHz.) AUD_PWM is driven low or released (high impedance), never driven high; AUD_SD is high only while
  // the tone sounds.
  reg [15:0] bc = 16'd0;
  reg sq = 1'b0;
  always @(posedge clk) if (bc == CLK_HZ / 2000 - 1) begin bc <= 16'd0; sq <= ~sq; end else bc <= bc + 16'd1;
  wire bon = SW[1] && alarm_on;
  assign AUD_PWM = (bon && sq) ? 1'bz : 1'b0;
  assign AUD_SD = bon;
  assign JA = {alarm_on, hold, link, dsq};             // JA4 alarm, JA3 hold, JA2 link, JA1 the demo-second toggle

  // ================================================================================================================ serial line and Ethernet, once a demo second
  // "LS,F00123,X+012,Y-003,Z+064,T+25.0,V2048,M000,Q00000,A30\r\n" (58 characters)
  // F frame (5 digits), X Y the tared tilt and Z the tilt in 1/64 g, T temperature in degrees C (" --.-" before the sensor answers), V the
  // VAUX3 code 0..4095, M the microphone level, Q its frequency in Hz, A the alarm. The texts are the ones shown on the screen this frame;
  // the line is fixed at the demo second (uline) and sent one byte each time the transmitter is free (5 ms at 115 200 baud).
  reg [8 * 58 - 1:0] uline = {58{8'h20}};
  reg [6:0] u_i = 7'd58;
  wire u_busy;
  reg u_go = 1'b0;
  reg [7:0] u_b = 8'h20;
  // CLKS_PER_BIT: 868 at 100 MHz, 217 at 25 MHz (115 207 baud)
  dm_uart_tx #(.CLKS_PER_BIT((CLK_HZ + 57600) / 115200)) uart (.clk(clk), .go(u_go), .byte_in(u_b), .busy(u_busy), .tx(UART_RXD_OUT));
  always @(posedge clk) begin
    u_go <= 1'b0;
    if (dsec) begin
      uline <= {"LS,F", s_frame, ",X", s_x, ",Y", s_y, ",Z", s_z, ",T", s_t, ",V", s_xv, ",M", s_mic, ",Q", s_fq, ",A", s_al, 8'h0D, 8'h0A};
      u_i <= 7'd0;
      // the Ethernet status (16 bytes): frame (2), demo second (2), ADT7420 register (2), x, y, z (3), microphone level (1), VAUX3 code (2),
      // frequency (2), alarm (1), flags (1: bit 3 alarm on, 2 hold, 1 link, 0 logo read)
      st_v <= {frame_n, dsec_n, traw, ax, ay, az, 1'b0, mic, 4'd0, xv3, freq[15:0], 1'b0, alarm, 4'd0, alarm_on, hold, link, logo_ok}; st_t <= ~st_t;
    end else if (u_i < 7'd58 && !u_busy && !u_go) begin u_b <= uline[8 * (57 - u_i) +: 8]; u_go <= 1'b1; u_i <= u_i + 7'd1; end
  end
endmodule
