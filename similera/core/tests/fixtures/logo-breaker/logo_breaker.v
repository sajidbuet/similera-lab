// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Logo breaker (report 69, candidate A): a brick-breaking game whose wall is a logo read from the microSD card, using every part of the Nexys
// A7-100T at once. Own code, written for SIMILERA's demos and tests. The two logo pictures on the card (sdcard/SIMILERA.BMP, SAJIDLAB.BMP)
// are the author's artwork under CC BY-NC-ND 4.0 (see LICENSE-ARTWORK.txt); they are not covered by the code's licence.
//
// Files: logo_breaker.v (this top module: video, game, text, LEDs, 7-segment, serial line), dm_io.v (sensors, XADC, microphone, PS/2,
// serial transmitter, 7-segment scan), dm_sdfat.v (microSD card), dm_qspi.v (flash), dm_eth.v (Ethernet), logo_breaker.xdc (pins).
// Clock: everything runs on `clk` except the Ethernet MAC's 50 MHz, made inside dm_eth. On the board (SIM = 0) `clk` is 25 MHz from an MMCM
// (CLK100MHZ x 10 / 40), which is also the VGA pixel clock: a pixel a clock, 59.5 frames a second, and one clock of 40 ns for the logic
// (the open tools could not close the design at 100 MHz, 2026-12-11). In board simulation (SIM = 1) `clk` is CLK100MHZ itself, as before.
// CLK_HZ is `clk`'s rate; the buses' and the serial line's dividers are computed from it. Slower rates (frames, the buses' clocks) come from
// counters and one-clock enable pulses, not from extra clocks.
//
// Video: 320x240 game pixels. SIM = 1 (default when SIMILERA's board simulator compiles the design, which defines SIMILERA_BOARD_SIM): SIMILERA's
// 320x240 simulation mode (a pixel every clock, 90 000 clocks a frame). SIM = 0: the board's 640x480 at 60 Hz, each game pixel 2x2.
// A "demo second" is 15 frames in SIM = 1 (Board Simulation shows at most 15 frames a second, report 74), 60 frames in SIM = 0 (one second of
// wall time at the target rate).
// The game moves once a frame, so its speeds are in game pixels a frame: on the board it runs at 60 frames a second; in board simulation it
// runs as fast as the simulator makes frames (the target is 30 a second).
//
// The card (FAT16, see dm_sdfat): SIMILERA.BMP and SAJIDLAB.BMP, 16-colour (4 bits a pixel) Windows BMPs, BITMAPINFOHEADER, at most 320x128,
// rows bottom-up, centred in the wall (y 16..143). The first logo is picked at random (a free-running LFSR mixed with the temperature and the
// tilt, sampled when the card is ready); after each completed level the other logo is loaded. Every 8x8 brick with a pixel that is not colour 0
// (the background) is a brick to break. Without a card, or with an unreadable file, the wall is the built-in logo (block RAM).
//
//   BTNL/BTNR, PS/2 A/D  paddle        BTNU/BTND  ball speed 1..4        BTNC, PS/2 F  missile (3 a life)        CPU RESET  restart
//   SW0, PS/2 P  pause    SW1  sound    SW2  paddle on the tilt    SW3  paddle on XADC VAUX3 (JXADC1/7)    SW4  a loud sound fires a missile
//   SW14  autopilot (the paddle follows the ball)    SW13  Ethernet on (with ETH_SW = 1)    SW4  also switches the microphone on (MIC_SW = 1)
//   The paddle follows the first of SW14, SW2, SW3 that is on; else the buttons, A/D keys and network commands move it.
//   LD15..13 lives, LD12..10 missiles, LD9 flashes on a hit, LD8 the logo was read, LD7..0 microphone level
//   7-segment: temperature (ADT7420) on the left, score on the right.  RGB LED 1 (LED16): the tilt as a colour (x red, y green, z blue, PWM);
//   RGB LED 2 (LED17): white flash on a hit, else green playing, blue paused, red game over, yellow card start-up or loading.
//   Serial line (115 200 baud, 8N1, transmit only): one line a demo second (frame, tilt, temperature, XADC, die temperature, score, high
//   score, lives, level). UART_TXD_IN (the PC's transmit line) is not used.
//   Ethernet: answers ARP and ping for 192.168.1.10; one UDP status frame a demo second to 192.168.1.1:5005; a UDP byte to port 5006:
//   L/R move the paddle, F fires.   Quad-SPI flash: the high score (A5h 5Ah + 4 BCD digits at FF0000h), read at start-up, written when
//   beaten (only with FLASH_WR = 1).
//   Audio: a beep on a hit with SW1.   JA1 toggles each demo second, JA2 playing, JA3 paused, JA4 hit.   JD1..4: shown on the screen.
//
// Parameters:
//   SIM       1: SIMILERA's 320x240 simulation video mode; 0: the board's 640x480 at 60 Hz. Default 1 when SIMILERA_BOARD_SIM is defined (the
//             board simulator), else 0 (synthesis for the board, and Run Simulation unless the testbench sets it).
//   CLEAR_N   (tests) a level is complete after CLEAR_N bricks (0, the default: when every brick is gone).
//   BEEP_HZ   the hit beep's pitch in Hz (default 2000; at least 191, so that half a period fits the 18-bit counter `bc`).
//   ETH_SW    1 (default): the Ethernet runs only while SW13 is on; 0: always on.
//   MIC_SW    1 (default): the microphone runs only while SW4 is on; 0: always on. (Each costs board-simulation speed.)
//   LIVES     lives in a game, 1..3 (default 3).
//   XADC_EXT  1: the XADC reads VAUX3 (JXADC1/JXADC7); 0: VAUX3 is tied to 0, because the open place-and-route cannot route the XADC's analog
//             pins yet. On the board build SW3's XADC paddle therefore reads 0 (the paddle stays at the left); the die temperature still
//             works. Default 1 under SIMILERA_BOARD_SIM, else 0.
//   FLASH_WR  1: a beaten high score is written to the flash; 0: it is never written, because flash read and write on the real board are
//             not yet verified (the high score is still read at start-up and kept until the board is reloaded). Default 1 under
//             SIMILERA_BOARD_SIM, else 0.
`ifdef SIMILERA_BOARD_SIM
`define LOGO_BREAKER_SIM 1
`else
`define LOGO_BREAKER_SIM 0
`endif
module logo_breaker #(parameter integer SIM = `LOGO_BREAKER_SIM, parameter integer CLEAR_N = 0, parameter integer BEEP_HZ = 2000,
                      parameter integer ETH_SW = 1, parameter integer MIC_SW = 1, parameter integer LIVES = 3,
                      parameter integer XADC_EXT = `LOGO_BREAKER_SIM, parameter integer FLASH_WR = `LOGO_BREAKER_SIM) (
  // The port names are the board's pin names; logo_breaker.xdc puts each port on its pin.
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
  // dm_video (dm_video.v): SIM = 1: 360 x 250 = 90 000 clocks a frame at a pixel a clock. SIM = 0: 800 x 525 at 25 MHz (a pixel a clock of
  // `clk`) = 59.5 frames a second. The game is 320x240 pixels (gx, gy): 2x2 screen pixels each on the board. VGA_R/G/B are 4 bits each; the
  // sync pulses are low-active.
  wire en = 1'b1;                                      // the pixel enable: every clock in both modes (kept as a name for the logic below)
  wire [9:0] gx, gy, gyn;                              // the game pixel; gyn: the game line drawn next (for the brick row, below)
  wire ftick, vis0, hs0, vs0;                          // once a frame after the visible part; a visible pixel; the sync lines for it
  dm_video #(.SIM(SIM), .LW(320)) video (.clk(clk), .hc(), .vc(), .x(gx), .y(gy), .yn(gyn), .vis(vis0), .ftick(ftick), .eol(), .eof(),
                                         .hs_n(hs0), .vs_n(vs0));

  // ================================================================================================================ the parts
  // demo seconds: `dsec` pulses for one clock every DSEC frames; `dsq` toggles with it (JA1); frame_n counts frames (it wraps at 65 536)
  reg [15:0] frame_n = 16'd0;
  reg [6:0] fsec = 7'd0;
  reg dsec = 1'b0, dsq = 1'b0;
  always @(posedge clk) begin
    dsec <= 1'b0;
    if (ftick) begin frame_n <= frame_n + 16'd1; if (fsec == DSEC - 1) begin fsec <= 7'd0; dsec <= 1'b1; dsq <= ~dsq; end else fsec <= fsec + 7'd1; end
  end
  // a free-running 16-bit LFSR (taps 16, 14, 13, 11), only used to pick the first logo
  reg [15:0] lfsr = 16'hACE1;
  always @(posedge clk) lfsr <= {lfsr[14:0], lfsr[15] ^ lfsr[13] ^ lfsr[12] ^ lfsr[10]};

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
  // the microphone's level 0..64, new each frame; off (0) while SW4 is off when MIC_SW = 1
  wire [6:0] mic;
  // M_CLK 2 MHz (2.08 MHz at 25 MHz)
  dm_pdm #(.MIC_DIV(CLK_HZ / 4000000)) pdm (.clk(clk), .on((MIC_SW == 0) || SW[4]), .frame(ftick), .M_CLK(M_CLK), .M_DATA(M_DATA), .M_LRSEL(M_LRSEL), .level(mic));
  // the PS/2 keyboard: kvalid pulses with each scan code (set 2), kmake high for a press, low for a release
  wire [7:0] kcode;
  wire kvalid, kmake;
  // (a 200 us gap starts a new word)
  dm_ps2rx #(.GAP(CLK_HZ / 5000)) ps2 (.clk(clk), .PS2_CLK(PS2_CLK), .PS2_DATA(PS2_DATA), .code(kcode), .valid(kvalid), .make(kmake));

  // ================================================================================================================ the card and the logo
  // dm_sdfat finds the file (the 8.3 name without the dot) and streams its bytes: `ob` with `ob_ok` and the offset `oidx`, one byte every
  // 36 clocks or so (about 20 on the board, where SCK is clk / 2 = 12.5 MHz). The BMP is decoded as it arrives; nothing of the file is kept
  // but the pixels and the palette. The start-up clock is at most 400 kHz at either rate (SLOW_DIV 250 at 100 MHz, 64 at 25 MHz).
  reg sel = 1'b0, ld_start = 1'b0;                     // sel: 0 SIMILERA.BMP, 1 SAJIDLAB.BMP; ld_start: a one-clock request to read it
  wire [87:0] fname = sel ? "SAJIDLABBMP" : "SIMILERABMP";
  wire card_ready, card_busy, card_done;
  wire [2:0] card_err;
  wire [31:0] fsize, oidx;
  wire [15:0] nblk, blk_done;
  wire [7:0] ob;
  wire ob_ok;
  dm_sdfat #(.SLOW_DIV(2 * ((CLK_HZ + 799999) / 800000)), .FAST_DIV(SIM ? 4 : 2)) card (.clk(clk), .SD_RESET(SD_RESET), .SD_SCK(SD_SCK), .SD_CMD(SD_CMD), .SD_DAT(SD_DAT), .start(ld_start), .name(fname),
    .ready(card_ready), .busy(card_busy), .done(card_done), .err(card_err), .fsize(fsize), .nblk(nblk), .blk_done(blk_done), .ob(ob), .ob_ok(ob_ok),
    .oidx(oidx));

  reg [3:0] fb [0:40959];                              // the wall: 320 x 128 colour indices (address y * 320 + x)
  reg [11:0] pal [0:15];                               // the BMP's palette as 12-bit RGB (4 bits a colour, as the VGA port)
  // fb is block RAM: one write port (this block; the clear, the card's pixels and the built-in logo all go through wr_*) and one clocked
  // read port (the screen, `fq` below). Two write statements with different addresses would make Yosys build it from logic (736% of the
  // LUTs in the first board build). The write block follows the declarations of wr_* below.
  // The built-in logo: SIMILERA.BMP made into logo_rom.mem and logo_pal.mem by tools/make_logo_rom.py, a block RAM filled when the FPGA is
  // configured (the simulators read the same files; every tool runs in the project folder). The wall shows it when there is no card, or
  // when the card's file is missing or unreadable (G_COPY copies it into fb); a logo read from the card replaces it. So the game runs on
  // the board without a microSD card.
  reg [3:0] rom [0:40959];
  reg [11:0] prom [0:15];
  initial begin $readmemh("logo_rom.mem", rom); $readmemh("logo_pal.mem", prom); end
  // bricks still standing: brick (row r, column c) is alive[r][c], 16 rows of 40. A brick is named by its key {r, c} (4 + 6 bits), not by
  // r * 40 + c: picking the row and the column out of a number would need a division by 40, which synthesis builds as a large divider.
  // (16 words of 40 bits rather than one 640-bit vector: a simulator works on 64 bits at a time, and every read, OR and mask of a 640-bit
  // vector costs ten of them each clock; Logo breaker ran faster in Verilator this way [M, report 74])
  reg [39:0] alive [0:15];
  integer ai;
  initial for (ai = 0; ai < 16; ai = ai + 1) alive[ai] = 40'd0;
  reg [9:0] left = 10'd0;                              // how many
  // the BMP header and the pixel stream. Header offsets: 10 pixel data offset, 14 header size (40 = BITMAPINFOHEADER), 18 width, 22 height,
  // 28 bits a pixel, 30 compression (0 = none), all little-endian; the palette is at 54..117 (16 entries of blue, green, red, 0). The rows
  // start at the pixel data offset, the bottom row first, two pixels a byte (the left one in the high nibble), each row padded to 4 bytes.
  // A BMP with a negative height (rows top-down) is refused (its height reads as more than 128).
  reg [31:0] b_off = 32'd0, b_w = 32'd0, b_h = 32'd0, b_hsz = 32'd0, b_comp = 32'd0;
  reg [15:0] b_bpp = 16'd0;
  reg [7:0] pb = 8'd0, pg = 8'd0;
  reg hdr_ok = 1'b0;
  reg [8:0] x0 = 9'd0, cbx = 9'd0;                     // left margin; the byte in the row
  reg [6:0] y0 = 7'd0;
  reg [7:0] row = 8'd0;
  // fb has one write port, so a byte's two pixels go in on two clocks: the high nibble at once, the low nibble (`lo_*`) on the next clock
  // without a byte (bytes come far apart). The write also marks the pixel's brick alive when the pixel is not colour 0.
  // the copy of the built-in logo: (cx, cy) the wall pixel read from `rom` this clock, its colour in `rq` one clock later, written to fb
  // through wr_* with (cp_x, cp_y) one clock after that (cp_v); so the copy also marks the bricks alive, as the card's pixels do
  reg [8:0] cx = 9'd0, cp_x = 9'd0;
  reg [6:0] cy = 7'd0, cp_y = 7'd0;
  reg cp_v = 1'b0;
  reg [3:0] rq = 4'd0;
  always @(posedge clk) rq <= rom[{1'b0, cy, 8'd0} + {3'd0, cy, 6'd0} + {7'd0, cx}];
  wire [15:0] cp_a = {1'b0, cp_y, 8'd0} + {3'd0, cp_y, 6'd0} + {7'd0, cp_x};           // cp_y * 320 + cp_x
  wire [9:0] cp_id = {cp_y[6:3], cp_x[8:3]};                                          // its brick's key
  reg lo_pend = 1'b0;
  reg [3:0] lo_pix = 4'd0;
  reg [15:0] lo_addr = 16'd0;
  reg [9:0] lo_id = 10'd0;
  reg wr_en = 1'b0;
  reg [15:0] wr_a = 16'd0;
  reg [3:0] wr_d = 4'd0;
  reg [9:0] wr_id = 10'd0;
  reg s_v = 1'b0; reg [9:0] s_id = 10'd0;                 // the write's brick marking (its key), one clock later (see the game block)
  always @(posedge clk) if (wr_en) fb[wr_a] <= wr_d;          // fb's one write port
  wire [8:0] rowbytes = ((b_w[8:0] + 9'd7) >> 3) << 2; // bytes a BMP row: width / 2 rounded up to a multiple of 4
  wire [7:0] yy = {1'b0, y0} + b_h[7:0] - 8'd1 - row;  // the wall row of this BMP row (rows are stored bottom-up)
  wire [9:0] xx = {1'b0, x0} + {cbx, 1'b0};            // the wall column of the byte's left pixel
  wire [15:0] a_hi = {yy, 8'd0} + {2'd0, yy, 6'd0} + {6'd0, xx};                  // yy * 320 + xx (256 + 64: shifts, no multiplier)
  wire [9:0] id_hi = {yy[6:3], xx[8:3]};              // its brick's key: row yy / 8, column xx / 8 (the BMP fits the 320x128 wall)
  wire [9:0] xx1 = xx + 10'd1;
  wire [9:0] id_lo = {yy[6:3], xx1[8:3]};

  // ================================================================================================================ game state
  // G_WAIT the card is starting up; G_CLEAR clear the wall (one word a clock, 40 960 clocks); G_LOAD read the BMP; G_PLAY the game;
  // G_OVER "GAME OVER" for 90 frames, then a new game.
  // G_COPY copy the built-in logo into the wall (one pixel a clock, 40 960 clocks): no card, or the card's file missing or unreadable.
  localparam [2:0] G_WAIT = 0, G_CLEAR = 1, G_LOAD = 2, G_PLAY = 3, G_OVER = 4, G_COPY = 5;
  reg [2:0] gs = G_WAIT;
  reg [15:0] ca = 16'd0;                               // clear address
  reg nocard = 1'b0;                                   // the card did not start (no card): every wall is the built-in logo
  reg builtin = 1'b0;                                  // the wall is the built-in logo (the reason is in `lerr`)
  reg [2:0] lerr = 3'd0;                               // 0 ok, 1..4 the card's error, 5 not a 16-colour BMP
  reg loaded = 1'b0;
  // Geometry in game pixels: the paddle is PW wide and 4 high at line PY; the side walls end at XL and XR; the wall of bricks is lines
  // WY0..WY1-1; a ball below YLOST is lost. The ball is 4 x 4 at (bx, by) and moves (vx, vy) a frame; |vy| is the speed `spd` (1..4).
  // The missile is 2 x 6 at (mx, my) and moves 6 up a frame. All signed, so a step past an edge can be seen and undone.
  localparam integer PW = 40, PY = 216, XL = 2, XR = 318, WY0 = 16, WY1 = 144, YLOST = 232;
  reg signed [10:0] px = 11'sd140, bx = 11'sd158, by = 11'sd212, vx = 11'sd1, vy = -11'sd2, mx = 11'sd0, my = 11'sd0;
  reg [2:0] spd = 3'd2;
  reg [1:0] lives = LIVES, msl = 2'd3;                 // lives left; missiles left (3 for each life and each level)
  // stuck: the ball sits on the paddle until it is served (`serve` counts 30 frames); mact: a missile is flying; kpause, kA, kD: the
  // P, A, D keys; fire: an F key press waiting for the next frame; armed: a loud sound may fire again (it was quiet since the last one)
  reg stuck = 1'b1, mact = 1'b0, paused = 1'b0, kpause = 1'b0, kA = 1'b0, kD = 1'b0, fire = 1'b0, armed = 1'b1;
  reg [5:0] serve = 6'd0;
  reg [15:0] score = 16'd0, hiscore = 16'd0;           // BCD
  reg [7:0] level = 8'd1;                              // BCD
  reg [9:0] hits = 10'd0;                              // bricks hit in this level (for CLEAR_N)
  reg [3:0] flash = 4'd0, beep = 4'd0;                 // frames left of the hit flash (LD9, LED17 white, JA4) and of the beep
  reg [6:0] over_n = 7'd0;                             // frames in G_OVER
  reg [4:0] bprev = 5'd0;                              // the buttons one frame ago {U, D, C, L, R}: a press is "now 1, before 0"
  // CPU_RESETN through three flip-flops. It is not a reset of the logic: every register starts from its initial value (set when the FPGA
  // is configured), and the button only restarts the game when it is released.
  reg [2:0] rsync = 3'b111;
  reg hitp = 1'b0;
  // the flash (dm_qspi at FF0000h): the high score as A5h 5Ah and four BCD digits, read once at start-up, written in G_OVER (FLASH_WR = 1)
  reg q_rd = 1'b0, q_wr = 1'b0, q_init = 1'b0, q_reading = 1'b0, fire_now;
  reg [7:0] q_w = 8'd0;
  wire [31:0] q_q;
  wire q_busy, q_done;
  dm_qspi #(.ADDR(24'hFF0000)) qspi (.clk(clk), .rd_go(q_rd), .wr_go(q_wr), .d({8'hA5, 8'h5A, hiscore}), .q(q_q), .busy(q_busy), .done(q_done),
    .QSPI_CSN(QSPI_CSN), .QSPI_DQ(QSPI_DQ));
  // Ethernet: the status of the last demo second, and the commands
  reg [127:0] st_v = 128'd0;
  reg st_t = 1'b0;
  // SW13 off holds the Ethernet's MMCM in reset: no 50 MHz clock (the run is several times faster without it). Off from the start, the PHY
  // stays in reset; switched off later, the Ethernet just stops (the PHY is not reset again, see dm_eth).
  wire eth_on = (ETH_SW == 0) || SW[13];
  wire [7:0] ecmd, erx, etx;
  wire ecmd_t, ecnt_t, elink, clk50;
  dm_eth eth (.CLK100MHZ(CLK100MHZ), .ETH_REFCLK(ETH_REFCLK), .ETH_RSTN(ETH_RSTN), .ETH_TXEN(ETH_TXEN), .ETH_TXD(ETH_TXD), .ETH_CRSDV(ETH_CRSDV),
    .ETH_RXERR(ETH_RXERR), .ETH_RXD(ETH_RXD), .ETH_MDC(ETH_MDC), .ETH_MDIO(ETH_MDIO), .ETH_INTN(ETH_INTN), .on(eth_on), .st_v(st_v), .st_t(st_t),
    .cmd(ecmd), .cmd_t(ecmd_t), .rx_n(erx), .tx_n(etx), .cnt_t(ecnt_t), .link(elink), .clk50_o(clk50));
  // From the 50 MHz domain: the toggles `ecmd_t` and `ecnt_t` through three flip-flops; a change copies the counters or the command (stable
  // by then). A command stays in `ecmd_new` / `ecmd_b` until the next frame tick, so the game (which moves at the frame tick) sees it once.
  reg [2:0] cts = 3'b000, nts = 3'b000;
  reg [7:0] rx_n = 8'd0, tx_n = 8'd0;
  reg ecmd_new = 1'b0;
  reg [7:0] ecmd_b = 8'h00;
  always @(posedge clk) begin
    cts <= {cts[1:0], ecmd_t}; nts <= {nts[1:0], ecnt_t};
    if (nts[2] != nts[1]) begin rx_n <= erx; tx_n <= etx; end
    if (cts[2] != cts[1]) begin ecmd_new <= 1'b1; ecmd_b <= ecmd; end
    else if (ftick) ecmd_new <= 1'b0;
  end

  // adds 1 to a four-digit BCD number and stops at 9999
  function [15:0] bcd_inc(input [15:0] v);
    reg [16:0] t;
    begin
      t = {1'b0, v} + 17'd1;
      if (t[3:0] == 4'd10) t = t + 17'h6;
      if (t[7:4] == 4'd10) t = t + 17'h60;
      if (t[11:8] == 4'd10) t = t + 17'h600;
      if (t[15:12] == 4'd10) t = 17'h09999;
      bcd_inc = t[15:0];
    end
  endfunction
  // the brick at game pixel (x, y) of the wall: (y / 8 - 2) * 40 + x / 8 (the wall starts at line 16)
  function [9:0] brick_at(input signed [10:0] x, input signed [10:0] y);
    reg [9:0] r;
    begin r = {5'd0, y[7:3]} - 10'd2; brick_at = {r[3:0], x[8:3]}; end   // the key {row, column}
  endfunction
  wire signed [10:0] cxn = bx + vx + 11'sd2, cyn = by + vy + 11'sd2;     // the ball's centre after this frame's move
  wire in_w_b = cyn >= WY0 && cyn < WY1 && cxn >= 0 && cxn < 320;
  wire [9:0] bid = brick_at(cxn, cyn);
  wire in_w_m = my - 11'sd6 >= WY0 && my - 11'sd6 < WY1;                  // the missile's next position is in the wall
  wire [9:0] mid = brick_at(mx, my - 11'sd6);
  // The hit tests in two register stages (the brick's number, then its `alive` bit): the ball and the missile move only at the frame tick,
  // so the registered values are this frame's long before the tick. This keeps the brick arithmetic and the 640-to-1 choice of `alive` out
  // of the path to the tick's update, which then has a whole clock.
  reg [9:0] bid_r = 10'd0, mid_r = 10'd0;
  reg inb_r = 1'b0, inm_r = 1'b0, bhit = 1'b0, mhit = 1'b0;
  reg [9:0] bmask = 10'd0, mmask = 10'd0;                           // the brick under the ball, under the missile (one clock later)
  always @(posedge clk) begin
    bid_r <= bid; mid_r <= mid; inb_r <= in_w_b; inm_r <= in_w_m;
    bhit <= inb_r && alive[bid_r[9:6]][bid_r[5:0]]; mhit <= inm_r && alive[mid_r[9:6]][mid_r[5:0]];
    bmask <= bid_r; mmask <= mid_r;
  end
  wire level_done = (left == 10'd0) || (CLEAR_N != 0 && hits >= CLEAR_N);
  wire signed [10:0] tilt_px = 11'sd140 + {{2{ax[7]}}, ax, 1'b0};          // SW2: 140 + 2 * ax (1 g of tilt moves the paddle 128 pixels)
  wire [21:0] xadc_px = xv3 * 10'd280;                                     // SW3: xv3 * 280 / 4096 = 0..279 (bits 21..12)
  wire signed [10:0] xa_px = XL + $signed({1'b0, xadc_px[21:12]});          // the XADC paddle position before the clamp
  wire signed [10:0] pstep_l = (ecmd_new && ecmd_b == "L") ? 11'sd16 : 11'sd4;   // a step left: 16 for a network command, else 4
  wire signed [10:0] pstep_r = (ecmd_new && ecmd_b == "R") ? 11'sd16 : 11'sd4;   // a step right

  // The game: one always block. Requests to the other modules are one-clock pulses (cleared here, set below). In G_PLAY everything
  // happens at the frame tick.
  always @(posedge clk) begin
    ld_start <= 1'b0; q_rd <= 1'b0; q_wr <= 1'b0; wr_en <= 1'b0; hitp <= 1'b0; cp_v <= 1'b0;
    rsync <= {rsync[1:0], CPU_RESETN};
    // the flash: read the high score once
    if (!q_init && !q_busy) begin q_init <= 1'b1; q_rd <= 1'b1; q_reading <= 1'b1; end
    if (q_done && q_reading) begin q_reading <= 1'b0; if (q_q[31:16] == 16'hA55A) hiscore <= q_q[15:0]; end   // else (blank flash) 0
    // keys (scan code set 2): A 1Ch and D 23h held move the paddle, F 2Bh fires, P 4Dh toggles the pause
    if (kvalid) case (kcode)
      8'h1C: kA <= kmake;
      8'h23: kD <= kmake;
      8'h2B: if (kmake) fire <= 1'b1;
      8'h4D: if (kmake) kpause <= ~kpause;
      default: ;
    endcase
    // what fires a missile this frame: a key (latched in `fire`), BTNC, an "F" from the network, a loud sound with SW4 (re-armed when quiet)
    // (fire_now is a temporary: a blocking assignment, used in this clock only)
    fire_now = fire || (BTNC && !bprev[2]) || (ecmd_new && ecmd_b == "F") || (SW[4] && armed && mic >= 7'd24);
    // the sound trigger has hysteresis: it fires at level 24 or more, and re-arms only after a frame below 12
    if (ftick) begin
      if (SW[4] && armed && mic >= 7'd24) armed <= 1'b0;
      else if (mic < 7'd12) armed <= 1'b1;
    end
    // the frame buffer's write port: the clear, the pixels
    // (the RAM itself is written in its own block, next to `fb`); a pixel that is not colour 0 marks its brick alive
    // (one clock later, through s_v and s_id, so that the brick's row and column decode has a clock of its own)
    s_v <= wr_en && wr_d != 4'd0; s_id <= wr_id;
    if (s_v && !alive[s_id[9:6]][s_id[5:0]]) begin alive[s_id[9:6]][s_id[5:0]] <= 1'b1; left <= left + 10'd1; end
    // the built-in logo's copy, second step: the pixel read one clock ago goes to the write port
    if (cp_v) begin wr_en <= 1'b1; wr_a <= cp_a; wr_d <= rq; wr_id <= cp_id; end
    case (gs)
      // the card is ready: pick the first logo and load it; the card failed to start (no card): copy the built-in logo
      G_WAIT: if (card_ready) begin
          sel <= lfsr[0] ^ traw[3] ^ ax[0] ^ ay[0] ^ xt[0]; gs <= G_CLEAR; ca <= 16'd0; for (ai = 0; ai < 16; ai = ai + 1) alive[ai] <= 40'd0; left <= 10'd0;
        end else if (card_done && card_err != 3'd0) begin
          lerr <= card_err; nocard <= 1'b1; gs <= G_COPY; cx <= 9'd0; cy <= 7'd0; for (ai = 0; ai < 16; ai = ai + 1) alive[ai] <= 40'd0; left <= 10'd0;
        end
      G_CLEAR: begin
          wr_en <= 1'b1; wr_a <= ca; wr_d <= 4'd0; ca <= ca + 16'd1;
          if (ca == 16'd40959) begin ld_start <= 1'b1; gs <= G_LOAD; hdr_ok <= 1'b0; row <= 8'd0; cbx <= 9'd0; loaded <= 1'b0; builtin <= 1'b0; end
        end
      // each byte of the file: the header fields, the palette, then the pixels (two a byte); at byte 34 the header is checked
      // (4 bits a pixel, no compression, a 40-byte header, 1..320 x 1..128, pixels after the palette) and the logo is centred (x0, y0)
      G_LOAD: begin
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
            // a pixel byte: write the left pixel now, keep the right one for the next clock; the row's padding bytes write nothing
            if (hdr_ok && oidx >= b_off && row < b_h[7:0]) begin
              if ({cbx, 1'b0} < b_w[9:0]) begin wr_en <= 1'b1; wr_a <= a_hi; wr_d <= ob[7:4]; wr_id <= id_hi; end
              lo_pend <= ({cbx, 1'b0} + 10'd1 < b_w[9:0]); lo_pix <= ob[3:0]; lo_addr <= a_hi + 16'd1; lo_id <= id_lo;
              if (cbx == rowbytes - 9'd1) begin cbx <= 9'd0; row <= row + 8'd1; end else cbx <= cbx + 9'd1;
            end
          end else if (lo_pend) begin lo_pend <= 1'b0; wr_en <= 1'b1; wr_a <= lo_addr; wr_d <= lo_pix; wr_id <= lo_id; end
          // the end of the file (after the last write): the logo is used if the card read it, the header was right and at least one
          // brick has a pixel; else the built-in logo, with the reason in `lerr`
          if (card_done && !ob_ok && !lo_pend && !wr_en) begin
            loaded <= card_err == 3'd0 && hdr_ok && left != 10'd0;
            if (card_err != 3'd0 || !hdr_ok || left == 10'd0) begin
              lerr <= (card_err != 3'd0) ? card_err : 3'd5; gs <= G_COPY; cx <= 9'd0; cy <= 7'd0; for (ai = 0; ai < 16; ai = ai + 1) alive[ai] <= 40'd0; left <= 10'd0; s_v <= 1'b0;
            end else begin
              lerr <= 3'd0; gs <= G_PLAY; hits <= 10'd0; stuck <= 1'b1; serve <= 6'd0; mact <= 1'b0;
            end
          end
        end
      // the built-in logo, first step: read pixel (cx, cy) and its palette entry; the last pixel goes in two clocks after the state ends
      G_COPY: begin
          cp_v <= 1'b1; cp_x <= cx; cp_y <= cy;
          if (cy == 7'd0 && cx < 9'd16) pal[cx[3:0]] <= prom[cx[3:0]];
          if (cx == 9'd319) begin cx <= 9'd0; cy <= cy + 7'd1; end else cx <= cx + 9'd1;
          if (cx == 9'd319 && cy == 7'd127) begin
            builtin <= 1'b1; loaded <= 1'b0; gs <= G_PLAY; hits <= 10'd0; stuck <= 1'b1; serve <= 6'd0; mact <= 1'b0;
          end
        end
      G_PLAY: if (ftick) begin
          bprev <= {BTNU, BTND, BTNC, BTNL, BTNR};
          paused <= SW[0] ^ kpause;
          if (BTNU && !bprev[4] && spd != 3'd4) spd <= spd + 3'd1;
          if (BTND && !bprev[3] && spd != 3'd1) spd <= spd - 3'd1;
          if (flash != 4'd0) flash <= flash - 4'd1;
          if (beep != 4'd0) beep <= beep - 4'd1;
          if (!(SW[0] ^ kpause)) begin
            // the paddle: autopilot (centred under the ball), the tilt, the XADC, else buttons and keys (4 pixels a frame) or a network
            // command (16 pixels). Every position is clamped to XL..XR-PW (the paddle never passes a side wall); the XADC position is
            // XL + 0..279, so its last few steps stay at XR-PW.
            if (SW[14]) px <= (bx - 11'sd18 < XL) ? XL : (bx - 11'sd18 > XR - PW) ? XR - PW : bx - 11'sd18;
            else if (SW[2]) px <= (tilt_px < XL) ? XL : (tilt_px > XR - PW) ? XR - PW : tilt_px;
            else if (SW[3]) px <= (xa_px > XR - PW) ? XR - PW : xa_px;
            else begin
              if (BTNL || kA || (ecmd_new && ecmd_b == "L")) px <= (px - pstep_l < XL) ? XL : px - pstep_l;
              else if (BTNR || kD || (ecmd_new && ecmd_b == "R")) px <= (px + pstep_r > XR - PW) ? XR - PW : px + pstep_r;
            end
            // the bricks hit this frame (by the missile: mact && mhit, by the ball: !stuck && bhit) are cleared in one write
            begin if (mact && mhit) alive[mmask[9:6]][mmask[5:0]] <= 1'b0; if (!stuck && bhit) alive[bmask[9:6]][bmask[5:0]] <= 1'b0; end
            // the missile: fired from the paddle's middle (one at a time, not before the serve); it removes the first brick it meets
            fire <= 1'b0;
            if (fire_now && !mact && msl != 2'd0 && !stuck) begin mact <= 1'b1; mx <= px + PW / 2; my <= PY - 2; msl <= msl - 2'd1; end
            else if (mact) begin
              if (mhit) begin
                left <= left - 10'd1; mact <= 1'b0;
                score <= bcd_inc(score); hits <= hits + 10'd1; flash <= 4'd6; beep <= 4'd4; hitp <= 1'b1;
              end else if (my - 11'sd6 < WY0) mact <= 1'b0;
              else my <= my - 11'sd6;
            end
            // the ball: on the paddle until served (30 frames); then a brick at its next centre is removed and the ball turns back
            // vertically; else it bounces off the side walls, the top (line 14) and the paddle, whose five 8-pixel zones set vx to
            // -2, -1, +-1 (keeps the direction), +1, +2; below YLOST it is lost (a life, or the game)
            if (stuck) begin
              bx <= px + PW / 2 - 2; by <= PY - 4;
              if (serve == 6'd30) begin stuck <= 1'b0; serve <= 6'd0; vx <= 11'sd1; vy <= -$signed({8'd0, spd}); end else serve <= serve + 6'd1;
            end else begin
              if (bhit) begin
                left <= left - 10'd1; vy <= -vy;
                score <= bcd_inc(score); hits <= hits + 10'd1; flash <= 4'd6; beep <= 4'd4; hitp <= 1'b1;
                bx <= (bx + vx < XL) ? XL : (bx + vx > XR - 4) ? XR - 4 : bx + vx;
              end else begin
                if (bx + vx < XL) begin bx <= XL; vx <= -vx; end
                else if (bx + vx > XR - 4) begin bx <= XR - 4; vx <= -vx; end
                else bx <= bx + vx;
                if (by + vy < 14) begin by <= 11'sd14; vy <= $signed({8'd0, spd}); end
                else if (vy > 0 && by + vy + 4 >= PY && by + 4 <= PY && bx + vx + 4 > px && bx + vx < px + PW) begin
                  by <= PY - 4; vy <= -$signed({8'd0, spd});
                  vx <= (bx + 2 < px + 8) ? -11'sd2 : (bx + 2 < px + 16) ? -11'sd1 : (bx + 2 < px + 24) ? ((vx < 0) ? -11'sd1 : 11'sd1)
                      : (bx + 2 < px + 32) ? 11'sd1 : 11'sd2;
                end else if (by + vy > YLOST) begin
                  stuck <= 1'b1; serve <= 6'd0; mact <= 1'b0;
                  if (lives == 2'd1) begin lives <= 2'd0; gs <= G_OVER; over_n <= 7'd0; end else begin lives <= lives - 2'd1; msl <= 2'd3; end
                end else by <= by + vy;
              end
            end
            // a level done: the next level loads the other logo (the speed is kept, the missiles refilled)
            if (level_done && !stuck) begin
              level <= bcd_inc({8'd0, level}); sel <= ~sel; for (ai = 0; ai < 16; ai = ai + 1) alive[ai] <= 40'd0; left <= 10'd0; msl <= 2'd3;
              if (nocard) begin gs <= G_COPY; cx <= 9'd0; cy <= 7'd0; end else begin gs <= G_CLEAR; ca <= 16'd0; end
            end
          end
        end
      // game over: frame 0 keeps a beaten high score, frame 1 writes it to the flash (only with FLASH_WR = 1); after 90 frames a new game,
      // with the built-in logo again when there is no card, else with the logo read again
      G_OVER: if (ftick) begin
          if (over_n == 7'd0 && score > hiscore) begin hiscore <= score; q_w <= 8'd1; end
          if (over_n == 7'd1 && q_w == 8'd1) begin q_wr <= (FLASH_WR != 0); q_w <= 8'd0; end
          over_n <= over_n + 7'd1;
          if (over_n == 7'd90) begin
            score <= 16'd0; lives <= LIVES; msl <= 2'd3; level <= 8'd1; spd <= 3'd2;
            for (ai = 0; ai < 16; ai = ai + 1) alive[ai] <= 40'd0; left <= 10'd0;
            if (nocard) begin gs <= G_COPY; cx <= 9'd0; cy <= 7'd0; end else begin gs <= G_CLEAR; ca <= 16'd0; end
          end
        end
      default: gs <= G_WAIT;
    endcase
    // CPU RESET (on release): start again (the high score stays); ignored while the card is starting up, the wall is cleared or the logo loads
    if (!rsync[2] && rsync[1] && gs != G_WAIT && gs != G_CLEAR && gs != G_LOAD && gs != G_COPY) begin
      score <= 16'd0; lives <= LIVES; msl <= 2'd3; level <= 8'd1; spd <= 3'd2; stuck <= 1'b1; serve <= 6'd0; mact <= 1'b0;
      for (ai = 0; ai < 16; ai = ai + 1) alive[ai] <= 40'd0; left <= 10'd0;
      if (nocard) begin gs <= G_COPY; cx <= 9'd0; cy <= 7'd0; end else begin gs <= G_CLEAR; ca <= 16'd0; end
    end
  end

  // ================================================================================================================ numbers for the displays
  // updated once a frame (registers, so the per-pixel logic only selects)
  // The decimal digits come from dm_dec (dm_dec.v), which converts the values below in turn with one small converter: written as
  // v / 10, v % 10 ... each would be a full divider (the first board build ran out of logic on them). d_t*: the ADT7420 temperature
  // (hundreds, tens, ones, tenths), d_die*: the die temperature, d_rx*/d_tx*: frame counts. dd(k, d): digit d (0 the ones) of value k.
  wire signed [12:0] t13 = traw[15:3];                 // the ADT7420's 13-bit two's complement value, 1/16 degree C a step
  wire tneg = t13 < 0;
  wire [12:0] tabs = tneg ? -t13 : t13;
  wire [16:0] t10 = (tabs * 10 + 8) >> 4;              // tenths of a degree
  wire [21:0] diek = xt * 12'd504;                     // die temperature: code * 504 / 4096 - 273 (UG480: 503.975 and 273.15)
  wire [9:0] die_c = (diek[21:12] >= 10'd273) ? diek[21:12] - 10'd273 : 10'd0;
  // the values for dm_dec (instance at the end of the module): 0 t10, 1 die_c, 2 rx_n, 3 tx_n, 4 frame_n, 5 |ax|, 6 |ay|, 7 |az|, 8 xv3,
  // 9 blk_done (the card's progress)
  localparam integer NDEC = 10;
  wire [24*NDEC-1:0] dec;
  function [3:0] dd(input integer k, input integer d); dd = dec[24 * k + 4 * d +: 4]; endfunction
  reg [3:0] d_t1 = 0, d_t0 = 0, d_tt = 0, d_th = 0, d_die2 = 0, d_die1 = 0, d_die0 = 0, d_rx2 = 0, d_rx1 = 0, d_rx0 = 0, d_tx2 = 0, d_tx1 = 0, d_tx0 = 0;
  always @(posedge clk) if (ftick) begin
    d_tt <= dd(0, 0); d_t0 <= dd(0, 1); d_t1 <= dd(0, 2); d_th <= dd(0, 3);
    d_die2 <= dd(1, 2); d_die1 <= dd(1, 1); d_die0 <= dd(1, 0);
    d_rx2 <= dd(2, 2); d_rx1 <= dd(2, 1); d_rx0 <= dd(2, 0);
    d_tx2 <= dd(3, 2); d_tx1 <= dd(3, 1); d_tx0 <= dd(3, 0);
  end

  // ================================================================================================================ the screen
  // characters: 0..9, A..Z (10..35), space 36, . 37, / 38, - 39, + 40; a 3x5 font drawn 2x (6x10 in an 8x12 cell), 40 a line
  // Two text lines in game pixels: line 1 at y 1..10 (score, high score, lives, missiles, level), line 2 at y 229..238 (temperature,
  // die temperature D, Ethernet frames received/sent N, the Pmod JD pins J, and an 8-character status word). chr: ASCII to character code.
  function [5:0] chr(input [7:0] a);
    if (a >= "0" && a <= "9") chr = a - 8'd48;
    else if (a >= "A" && a <= "Z") chr = a - 8'd55;
    else if (a == ".") chr = 6'd37; else if (a == "/") chr = 6'd38; else if (a == "-") chr = 6'd39; else if (a == "+") chr = 6'd40;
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
      6'd40: glyph = 15'b000_010_111_010_000; default: glyph = 15'd0;
    endcase
  endfunction
  // the two lines' fixed text; the digits shown in them come from the case statements below (c1: line 1, c2: line 2), by column
  localparam [8*40-1:0] L1 = "SCORE 0000 HI 0000 LIVES 0 MSL 0 LV 00  ";
  localparam [8*40-1:0] L2 = "T+00.0 D000 N000/000 J0000 ........     ";
  wire [5:0] col = gx[8:3];                            // the text column 0..39 (8 game pixels each)
  reg [5:0] c1, c2;
  reg [63:0] word;                                     // the status word, columns 27..34 of line 2
  always @* begin
    case (col)
      6'd6: c1 = score[15:12]; 6'd7: c1 = score[11:8]; 6'd8: c1 = score[7:4]; 6'd9: c1 = score[3:0];
      6'd14: c1 = hiscore[15:12]; 6'd15: c1 = hiscore[11:8]; 6'd16: c1 = hiscore[7:4]; 6'd17: c1 = hiscore[3:0];
      6'd25: c1 = {4'd0, lives}; 6'd31: c1 = {4'd0, msl}; 6'd36: c1 = level[7:4]; 6'd37: c1 = level[3:0];
      default: c1 = chr(L1[8 * (39 - col) +: 8]);
    endcase
    // the status word: the card's progress, GAMEOVER, PAUSED, why the wall is the built-in logo (lerr 5 BAD BMP, 3 NO FILE, 1, 2, 4 NO CARD), or the logo
    if (gs == G_LOAD) word = (blk_done >= 16'd100) ? "LOAD 99+" : {"LOAD ", 8'd48 + dd(9, 1), 8'd48 + dd(9, 0), " "};
    else if (gs == G_WAIT || gs == G_CLEAR) word = "CARD... ";
    else if (gs == G_OVER) word = "GAMEOVER";
    else if (paused) word = "PAUSED  ";
    else if (gs == G_COPY) word = "ROM LOGO";
    else if (builtin) word = (lerr == 3'd5) ? "BAD BMP " : (lerr == 3'd3) ? "NO FILE " : (lerr != 3'd0) ? "NO CARD " : "ROM LOGO";
    else word = sel ? "SAJIDLAB" : "SIMILERA";
    case (col)
      6'd1: c2 = tok ? (tneg ? 6'd39 : 6'd40) : 6'd39; 6'd2: c2 = tok ? d_t1 : 6'd39; 6'd3: c2 = tok ? d_t0 : 6'd39; 6'd5: c2 = tok ? d_tt : 6'd39;
      6'd8: c2 = d_die2; 6'd9: c2 = d_die1; 6'd10: c2 = d_die0;
      6'd13: c2 = d_rx2; 6'd14: c2 = d_rx1; 6'd15: c2 = d_rx0; 6'd17: c2 = d_tx2; 6'd18: c2 = d_tx1; 6'd19: c2 = d_tx0;
      6'd22: c2 = {5'd0, JD[0] === 1'b1}; 6'd23: c2 = {5'd0, JD[1] === 1'b1}; 6'd24: c2 = {5'd0, JD[2] === 1'b1}; 6'd25: c2 = {5'd0, JD[3] === 1'b1};
      6'd27, 6'd28, 6'd29, 6'd30, 6'd31, 6'd32, 6'd33, 6'd34: c2 = chr(word[8 * (34 - col) +: 8]);
      default: c2 = chr(L2[8 * (39 - col) +: 8]);
    endcase
  end
  // the text pixel: each font pixel is 2 x 2 game pixels (grow: the font row, gcol: the font column; column 3 of a cell is the gap)
  wire t1row = gy >= 10'd1 && gy < 10'd11, t2row = gy >= 10'd229 && gy < 10'd239;
  wire [9:0] ty = t1row ? gy - 10'd1 : gy - 10'd229;
  wire [2:0] grow = ty[3:1];
  wire [1:0] gcol = gx[2:1];
  wire [14:0] gl = glyph(t1row ? c1 : c2);
  wire tbit = (t1row || t2row) && gcol != 2'd3 && gl[14 - (grow * 3 + gcol)];
  // the other layers, front to back: the text bands (y < 12 and y >= 228), the grey border (top lines 12..13, x < XL, x >= XR), the ball
  // (white), the paddle (cyan), the missile (yellow); `oon` low means none of them, so the wall or the dark background shows
  wire signed [10:0] sx = {1'b0, gx}, sy = {1'b0, gy};
  wire in_wall = gy >= WY0 && gy < WY1 && gx < 10'd320;
  wire [6:0] wy = gy[6:0] - 7'd16;                     // the wall row 0..127
  wire [15:0] fa = {1'b0, wy, 8'd0} + {3'd0, wy, 6'd0} + {6'd0, gx};            // the frame buffer address wy * 320 + gx
  // arow: the 40 bricks of the wall row (wy / 8) of the line being drawn, in a register, so the render only picks the column (gx / 8). It is
  // loaded every clock, one clock ahead: during the visible part for this line, during the horizontal blanking already for the next line
  // (vn), so the first pixel of a line has its row. This keeps the row choice out of the pixel path.
  wire [6:0] wyn = gyn[6:0] - 7'd16;
  reg [39:0] arow = 40'd0;
  integer ar;
  always @(posedge clk) arow <= alive[wyn[6:3]];
  reg [11:0] ocol;
  reg oon;
  always @* begin
    oon = 1'b1;
    if (gy < 10'd12 || gy >= 10'd228) ocol = tbit ? (t1row ? 12'hfff : 12'hfd4) : 12'h024;
    else if (gy < 10'd14 || gx < XL || gx >= XR) ocol = 12'h888;
    else if (sx >= bx && sx < bx + 4 && sy >= by && sy < by + 4) ocol = 12'hfff;
    else if (sx >= px && sx < px + PW && sy >= PY && sy < PY + 4) ocol = 12'h0ff;
    else if (mact && sx >= mx - 1 && sx < mx + 1 && sy >= my && sy < my + 6) ocol = 12'hff0;
    else begin oon = 1'b0; ocol = 12'h013; end
  end
  // stage 1: the frame buffer and the brick, the other layers; stage 2: the colour out (the sync lines are delayed the same)
  // Both stages advance with the pixel enable `en`, so the picture is two pixels late, and HS/VS are two pixels late too. The wall shows,
  // while loading, every pixel read so far; in play, the logo's colours of the bricks still standing.
  reg [3:0] fq = 4'd0;
  reg s_vis = 1'b0, s_wall = 1'b0, s_alive = 1'b0, s_on = 1'b0, s_hs = 1'b1, s_vs = 1'b1;
  reg [11:0] s_col = 12'd0;
  always @(posedge clk) if (en) begin
    fq <= fb[fa];
    s_vis <= vis0; s_wall <= in_wall; s_alive <= arow[gx[8:3]]; s_on <= oon; s_col <= ocol;
    s_hs <= hs0; s_vs <= vs0;
    VGA_HS <= s_hs; VGA_VS <= s_vs;
    if (!s_vis) {VGA_R, VGA_G, VGA_B} <= 12'h000;
    else if (s_on) {VGA_R, VGA_G, VGA_B} <= s_col;
    else if (s_wall && gs == G_LOAD) {VGA_R, VGA_G, VGA_B} <= (fq != 4'd0) ? pal[fq] : 12'h013;
    else if (s_wall && s_alive) {VGA_R, VGA_G, VGA_B} <= (fq != 4'd0) ? pal[fq] : pal[0];
    else {VGA_R, VGA_G, VGA_B} <= s_col;
  end

  // ================================================================================================================ LEDs, display, sound, Pmod
  // RGB LED PWM: pw[12:10] steps through 8 levels every 8192 clocks (about 12 kHz at 100 MHz, 3 kHz at 25 MHz); a colour is on for `lr`, `lg`, `lb` eighths of that,
  // its tilt |a| / 8, at most 7 (reached at 56, about 0.9 g)
  reg [12:0] pw = 13'd0;
  always @(posedge clk) pw <= pw + 13'd1;
  wire [7:0] aax = ax[7] ? -ax : ax, aay = ay[7] ? -ay : ay, aaz = az[7] ? -az : az;
  wire [2:0] lr = (aax[7:3] > 5'd7) ? 3'd7 : aax[5:3], lg = (aay[7:3] > 5'd7) ? 3'd7 : aay[5:3], lb = (aaz[7:3] > 5'd7) ? 3'd7 : aaz[5:3];
  assign LED16_R = pw[12:10] < lr;
  assign LED16_G = pw[12:10] < lg;
  assign LED16_B = pw[12:10] < lb;
  wire white = flash != 4'd0;
  assign LED17_R = white || gs == G_OVER || gs == G_LOAD || gs == G_WAIT || gs == G_CLEAR || gs == G_COPY;
  assign LED17_G = white || (gs == G_PLAY && !paused) || gs == G_LOAD || gs == G_WAIT || gs == G_CLEAR || gs == G_COPY;
  assign LED17_B = white || (gs == G_PLAY && paused);
  wire [3:0] mbar = (mic >= 7'd64) ? 4'd8 : mic[6:3];  // the microphone bar: one LED for each 8 of the level, 0..8
  // LED[15:13] lives, [12:10] missiles, [9] hit flash, [8] the logo was read, [7:0] the bar (LED0 first)
  always @(posedge clk) LED <= {lives >= 2'd3, lives >= 2'd2, lives >= 2'd1, msl >= 2'd3, msl >= 2'd2, msl >= 2'd1, flash != 4'd0, loaded,
                                 8'hFF >> (4'd8 - mbar)};
  wire [6:0] seg;
  wire [39:0] digits = {tok ? {d_th != 0 ? {1'b0, d_th} : 5'd12} : 5'd11, tok ? {1'b0, d_t1} : 5'd11, tok ? {1'b0, d_t0} : 5'd11,
                        tok ? {1'b0, d_tt} : 5'd11, {1'b0, score[15:12]}, {1'b0, score[11:8]}, {1'b0, score[7:4]}, {1'b0, score[3:0]}};
  // digits 7..4: [hundreds or blank][tens][ones.][tenths]; the BCD score on 3..0 (digit 0, the right-most, is digits[4:0])
  // Codes of dm_seg7: 11 is "-" (shown while the sensor has not answered), 12 blank. The sign of a temperature below 0 is not shown.
  dm_seg7 #(.SCAN_BITS(SIM ? 14 : 12)) seg7 (.clk(clk), .digits(digits), .dp(tok ? 8'b0010_0000 : 8'd0), .seg(seg), .DP(DP), .AN(AN));
  assign {CG, CF, CE, CD, CC, CB, CA} = seg;
  // the beep: a square wave of BEEP_HZ while `beep` counts down, with SW1
  // (4 frames: 67 ms on the board.) AUD_PWM is driven low or released (high impedance), never driven high; AUD_SD is high only while
  // the beep sounds.
  localparam integer HALF = CLK_HZ / 2 / BEEP_HZ;
  reg [17:0] bc = 18'd0;
  reg sq = 1'b0;
  always @(posedge clk) if (bc == HALF - 1) begin bc <= 18'd0; sq <= ~sq; end else bc <= bc + 18'd1;
  wire bon = SW[1] && beep != 4'd0;
  assign AUD_PWM = (bon && sq) ? 1'bz : 1'b0;
  assign AUD_SD = bon;
  assign JA = {flash != 4'd0, paused, gs == G_PLAY, dsq};    // JA4 hit, JA3 paused, JA2 playing, JA1 the demo-second toggle

  // ================================================================================================================ serial line and Ethernet, once a demo second
  // "LB F00123 X+012 Y-003 Z+064 T+25.0 A2048 D041 S0123 H0456 L3 V01\r\n" (66 characters)
  // F frame (5 digits), X Y Z tilt in 1/64 g, T temperature in degrees C (the last value read), A the VAUX3 code 0..4095, D the die
  // temperature in degrees C, S score, H high score, L lives, V level. At 115 200 baud the line takes 5.7 ms.
  // The digits are fixed just after the demo second (u_f), then `uch` gives character u_i, one byte each time the transmitter is free.
  reg [7:0] u_i = 8'd66;
  reg [3:0] u_f [0:34];                                // the digits of the line, fixed at its start (35 digits)
  reg u_xs = 1'b0, u_ys = 1'b0, u_zs = 1'b0, u_ts = 1'b0;
  wire u_busy;
  reg u_go = 1'b0;
  reg [7:0] u_b = 8'h20;
  wire [7:0] aaxx = ax[7] ? -ax : ax, aayy = ay[7] ? -ay : ay, aazz = az[7] ? -az : az;
  // CLKS_PER_BIT: 868 at 100 MHz, 217 at 25 MHz (115 207 baud)
  dm_uart_tx #(.CLKS_PER_BIT((CLK_HZ + 57600) / 115200)) uart (.clk(clk), .go(u_go), .byte_in(u_b), .busy(u_busy), .tx(UART_RXD_OUT));
  localparam [8*66-1:0] UL = {"LB F00000 X+000 Y+000 Z+000 T+00.0 A0000 D000 S0000 H0000 L0 V00", 8'h0D, 8'h0A};
  function [7:0] uch(input [7:0] i);
    reg [7:0] t;
    begin
      t = UL[8 * (65 - i) +: 8];
      case (i)
        8'd4, 8'd5, 8'd6, 8'd7, 8'd8: uch = 8'd48 + u_f[i - 8'd4];
        8'd11: uch = u_xs ? "-" : "+"; 8'd12, 8'd13, 8'd14: uch = 8'd48 + u_f[i - 8'd7];
        8'd17: uch = u_ys ? "-" : "+"; 8'd18, 8'd19, 8'd20: uch = 8'd48 + u_f[i - 8'd10];
        8'd23: uch = u_zs ? "-" : "+"; 8'd24, 8'd25, 8'd26: uch = 8'd48 + u_f[i - 8'd13];
        8'd29: uch = u_ts ? "-" : "+"; 8'd30, 8'd31: uch = 8'd48 + u_f[i - 8'd16]; 8'd33: uch = 8'd48 + u_f[16];
        8'd36, 8'd37, 8'd38, 8'd39: uch = 8'd48 + u_f[i - 8'd19];
        8'd42, 8'd43, 8'd44: uch = 8'd48 + u_f[i - 8'd21];
        8'd47, 8'd48, 8'd49, 8'd50: uch = 8'd48 + u_f[i - 8'd23];
        8'd53, 8'd54, 8'd55, 8'd56: uch = 8'd48 + u_f[i - 8'd25];
        8'd59: uch = 8'd48 + u_f[32];
        8'd62, 8'd63: uch = 8'd48 + u_f[i - 8'd29];
        default: uch = t;
      endcase
    end
  endfunction
  // The digits are taken u_wait clocks after the demo second (400 > 2 * 18 * NDEC): by then dm_dec has converted every value at least once
  // since frame_n moved on.
  reg [8:0] u_wait = 9'd0;
  always @(posedge clk) begin
    u_go <= 1'b0;
    if (u_wait != 9'd0) u_wait <= u_wait - 9'd1;
    if (dsec) begin
      // the Ethernet status (16 bytes): frame (2), score BCD (2), lives (1), level BCD (1), ADT7420 register (2), x, y, z (3), VAUX3 code
      // (2), die temperature code (2), 0 (1)
      st_v <= {frame_n, score, 6'd0, lives, level, traw, ax, ay, az, 4'd0, xv3, 4'd0, xt, 8'd0}; st_t <= ~st_t;
      u_wait <= 9'd400;
    end else if (u_wait == 9'd1) begin
      u_f[0] <= dd(4, 4); u_f[1] <= dd(4, 3); u_f[2] <= dd(4, 2); u_f[3] <= dd(4, 1); u_f[4] <= dd(4, 0);
      u_xs <= ax[7]; u_f[5] <= dd(5, 2); u_f[6] <= dd(5, 1); u_f[7] <= dd(5, 0);
      u_ys <= ay[7]; u_f[8] <= dd(6, 2); u_f[9] <= dd(6, 1); u_f[10] <= dd(6, 0);
      u_zs <= az[7]; u_f[11] <= dd(7, 2); u_f[12] <= dd(7, 1); u_f[13] <= dd(7, 0);
      u_ts <= tneg; u_f[14] <= dd(0, 2); u_f[15] <= dd(0, 1); u_f[16] <= dd(0, 0);
      u_f[17] <= dd(8, 3); u_f[18] <= dd(8, 2); u_f[19] <= dd(8, 1); u_f[20] <= dd(8, 0);
      u_f[21] <= dd(1, 2); u_f[22] <= dd(1, 1); u_f[23] <= dd(1, 0);
      u_f[24] <= score[15:12]; u_f[25] <= score[11:8]; u_f[26] <= score[7:4]; u_f[27] <= score[3:0];
      u_f[28] <= hiscore[15:12]; u_f[29] <= hiscore[11:8]; u_f[30] <= hiscore[7:4]; u_f[31] <= hiscore[3:0];
      u_f[32] <= {2'd0, lives}; u_f[33] <= level[7:4]; u_f[34] <= level[3:0];
      u_i <= 8'd0;
    end else if (u_i < 8'd66 && !u_busy && !u_go) begin u_b <= uch(u_i); u_go <= 1'b1; u_i <= u_i + 8'd1; end
  end

  // the decimal digits of the numbers above (see dm_dec.v): each value zero-extended to 17 bits, in the order of NDEC's comment
  dm_dec #(.N(NDEC)) decs (.clk(clk), .bcd(dec), .vals({{1'd0, blk_done}, {9'd0, aazz}, {9'd0, aayy}, {9'd0, aaxx}, {5'd0, xv3}, {1'd0, frame_n}, {9'd0, tx_n},
    {9'd0, rx_n}, {7'd0, die_c}, t10}));
endmodule
